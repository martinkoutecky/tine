# Block regions and structural edits

`crates/tine-text/src/block_regions.rs` owns source structure for one raw
Markdown or Org block. Native code and `crates/lsdoc-wasm` compile the same
implementation. lsdoc supplies ownership; it follows mldoc's grammar, including
Org source blocks on the Markdown path and mldoc's fence-closing behavior.

`parse(raw, is_org)` derives `BlockRegions` from the shared single-block parser.
`from_blocks` reuses its AST. Coordinates are half-open raw UTF-8 byte ranges;
the frontend uses `render/spans.ts` for UTF-16 conversion. Literal ownership
includes nested containers and inline code/verbatim. Property entries, planning
timestamps, drawer rows and identity come only from accepted parser regions.
Sub-token splitting is confined to those regions. A planning timestamp at the
start of a line may have a glued body suffix; edits retain that suffix, detaching
it onto a body line when replacing the timestamp. Mid-prose timestamps remain
body content.

Window labels read the authored body from these bundled header and metadata ranges.
First-line labels keep the markup of the first visible authored line.

Document loads, templates, outline import and clipboard paste read a block's fold
from its last primary `collapsed` row whose value is `true` or `false`. A `false`
there overrides an embed's source fold. Native property
inventories retain the parser's top-level declaration order and value
spellings for query and ID lookup, with the existing recovery for a final
quote's author. The last normalized key match supplies the declared value
except for block identity. The first nonblank authored ID in source order
wins, including Markdown property drawers and Org head drawers following
LOGBOOK. Blank rows, duplicate IDs and later values stay in the source.

For a conflict copy, a retained block with the same exact winning ID
allows removal of that winner’s primary ID rows on the copy, including
repetitions. Other values, blanks, custom IDs, directives, Markdown drawers
and Org drawers after LOGBOOK stay intact. If a copy would still share a
winning ID with any other output block, the resolve refuses before saving.
The user can choose a side or correct the competing claims and retry.

Outline paste reads IDs from each block in its source format. `paste_ids`
returns distinct nonempty accepted IDs, trimmed and lower-cased, for holder
lookups and the loaded-holder index. Insertion uses the same spelling for
primary IDs when it decides which IDs to keep and which key to assign on a
move. A block without a nonblank ID falls back to the cut source's runtime
key, subject to collisions.

A numbered block has `number` as its own last list-type declaration after
property-key folding and editor whitespace trimming. The block DTO and draft
parse bundle carry the positive `own_numbered` facet. The menu and glyph use
the cached facet. The outline kernel, numbered-list edit and static export
use the same text rule.

A fold edit uses the same primary rows. Expanding clears the rows that say `true`
and retains other same-key source bytes. A collapse, and an explicit expansion for
a query or an embed, writes its value into every primary row that says `true` or
`false`, or adds one row when there is none; it writes nothing when the last such
row already has the value, and a collapse does not count rows a final quote took in.
The placement follows the block's source format.
The edit operates on one block using its existing regions. Generic property
edits retain their own rules for editing the authored property inventory.

A block's dates are read from the lines below its title. A first line that holds only
planning (`SCHEDULED:`, `DEADLINE:`, `CLOSED:`; any case, active or inactive) is title
text, as in Logseq, whatever follows below. A date there is one the parser reads, or a
keyword whose bracket opens with a calendar day (`planning_day`, the query's own test), up
to its closing bracket or the end of the line, whatever else it holds: no weekday, a time
range, words. One function decides it, `title_dates` in `block_regions/scan.rs`: that part
of the line is `BlockRegions::title_dates`, and its dates are in neither `planning` nor the
display tokens, so no reader of a date meets them. Two callers ask it: the query's own scan
(`planning_text`), which skips it, and a card moved between a board's tags, which gets no
tag on such a line. A first line with a marker or other words beside its date is no such
line, and neither is `SCHEDULED: <ask Alice>`.

A write takes one date from such a line, `BlockRegions::title_date`: the first on the line,
if the parser itself reads it and it is of the kind written. A date the picker did not
write (a later one on the line, or one without a weekday) stays in the title as it is;
delete it by hand. The new date goes on the line below. `picked_over` says which dates a
write replaces or clears: the block's own and that one. The date picker starts from the
first of them, the block's own before its title's (`picked_over_date`), so its time and
repeat are kept. A write that names only a day keeps the time and repeat of that same date.
The title line and the lines below it change in one edit, with every place measured in the
text the edit starts from. A sheet field with no value writes nothing on a block whose cell
shows no date.

`BlockRegions::apply` ends with one check (`keep_dated`): an edit that would leave a date
line as the first line (a property, id or fold row above it removed, a visible projection)
keeps an empty first line above it.

The render bundle and native date facets take their display tokens from this
same region pass. A line-leading run can display consecutive SCHEDULED and
DEADLINE tokens separated by whitespace, with any suffix after the run kept
as body text. If the first timestamp spans a newline, the run can continue on
its ending line. Following Logseq, native HTML, print and publication search
text omit the planning tokens from the body. These consumers use
`top_level_render_planning` with the existing block AST, without parsing again
or building structural regions. Completing a repeating task advances the dates of
this run too (`advanceRepeat`), each in its place. Structural edits still use the first
line-leading timestamp's range, which also covers CLOSED.

`BlockRegions::apply` sets/removes properties and planning, strips copy metadata
(in every spelling of its keys: `custom-id` is `custom_id`),
projects visible body, normalizes planning, inserts drawer rows and closes a
clock row. It uses regions for exactly the supplied raw and format. Clock value
interpretation lives in `logbook.rs`; the actual replacement goes through the
region door. Leaving the editor hoists accepted planning in a block with a title to the
place a new date takes, so to the end when a definition would take it as its term;
in a block that opens with a table, a quote, a footnote or a box, a date stays
where it was typed. Literal planning lookalikes remain in place. Debug builds reparse edits and compare the
header, unrelated metadata/drawers/planning and literal source slices.

Where a row Tine writes stands (a property, an id, a fold, a date, a clock, the
editor's hidden rows) is one answer, `block_regions/place.rs`, from what the
block's first line holds:

| First line | Example | Property row, date, clock |
|---|---|---|
| a title | `Title`, `TODO Title` | after the title and its dates |
| no title: a table, quote, footnote, or a box that never ends | `[^1]: x` | before the content; a date after an empty first line |
| a task, priority or heading mark, and such content on the same line | `TODO > q` | at the end of the block; the line stays whole |

Markdown id and list rows go to the end of the block where the parser reads
them there, else to the place in the table. A fold row goes to the place in the table,
or joins the block's property group where that stands lower (`BlockRegions::trails`,
for the fold command and a set of `collapsed` alike). The parser is asked after the write,
so no list of texts decides. It is asked without the rows that already end the block
(the last property group, and dates and drawers after it): a copy can drop them, so a
new row never leans on them. The end is not taken right under a `>` quote: under a
mark, or where a group already ends the block, one empty line goes before that group,
or before the row, and stays when the row is taken away. In Org the end of such a block is taken without an
empty line only where a drawer would be read, so a later row never leans on an
earlier one. An Org drawer is read only at the title or on the first line, so an
Org property on a marked line still breaks that line. Taking the date back from a
block without a title also takes the empty first line. A typed text that leaves no readable
place for the block's id, such as `$$` right after `\end{align}`, is refused with a
notice and kept in the editor (`Block.clockInParagraph.test.tsx`). Leaving the editor
keeps a date where it stands when no place reads it. One edit parses the block a small
fixed number of times, whatever its size: at most six for leaving the editor (a
definition under the title and a quote at the end), at most eight for a clock.

The title of a block is its first line with text that is no property, date or drawer;
without one, a new empty first line. The first row of a table, quote or list is the title only
where nothing stands above it, not even a blank line. A first line of dates alone (`title_dates`) is title text
and so the title: a mark goes in front of its dates, and it takes no tag. A block that opens with code and a page's property
block have no title. `Edit::Title` takes the title apart (heading, state, priority, the
rest) and is the one writer of those marks and of a tag at its end. When every part it is
asked for already stands so, the text stays byte for byte; otherwise the title is written
anew with single spaces and stands first, and what stood above it follows. Markup or code
among its words that ends on a lower line moves with it as one. A set state or priority always
has a space behind it. A line that
opens with a mark is the title also when a property follows on it, and takes no tag then; dates
before words on one line go below the title when a mark is set, which would hide them. A command in
the window reaches it through `src/document/edits/title.ts` (`changeTitle`, and an open editor
through its one commit, `editorCommit`), which also decides the clock and the repeat: only an
open task moves on, and only its dates that repeat change. Which state and priority a title has is
what it reads as once it stands first (`Edit::TitleFirst`, `titleMarks`), also where the block shows
none because the title stands below a property or behind a date; the state cycle and the flattening
of a table ask that. The clock stands in every state but `DOING` and `NOW`; taking the state away
leaves it as it is.

The window makes these edits with the regions it has cached. `regions_from_js` hands
over every field an edit reads, the title's marks and the id among them, so an edit in
the window writes the text the core writes (`src/editor/rowDoors.test.ts`).

A property region is whole lines. An Org drawer whose `:END:` shares its line with
other text is kept: a value in it changes in place, removing the last property leaves
the frame, and no row is added to it (the refusal says to put `:END:` on its own line).
In a page header with properties the text behind that `:END:` is not shown until it
stands on its own line.

A field of a block is every top-level property line with the same core
property-key identity, and its value is the last of those lines
(`BlockRegions::declares`); of several `id` lines it is the first that is not blank,
else the first, also when a query sorts, groups or totals by `id`. The core projects
that line last (`visit_block_properties`), so a reader takes the last value of any
name; a `#+id:` line is no `id` and is not projected. A cell, a panel and the CLI all edit it alike:
setting a new value refills every line in place, setting the shown value writes
nothing, and clearing removes every line. A same-named line inside a quote, a
list item, a box or code stays. `id` lines are never merged into one; a cell edits
the one the format reads. A new line from a cell uses the column label.
The parse the window gets names, with each field, the byte its value starts at
(`block_text::visit_block_properties`), each `id` declaration on its own row; Find and Replace read that position and
search for no equal text. The first drawn line of a PDF highlight is placed the
same way (`render::authored::body_lines`). Where the position is not known, the
text is found and not replaced.

Where a block's title ends and its rows begin is lsdoc's headline node: its
source span, mapped to raw by `tine_text::Positions`, the one parsed-to-stored conversion.
Rows after the title go to the end of that headline (`BlockRegions::title_end`),
and the Org drawer there is the block's own. An empty title before the
properties or drawer lsdoc reads at the title position (`*` then
`:PROPERTIES:`, `- id:: x`) ends where they start: the block's metadata begins
there. Any other node at the title position (a quote, `#+TITLE: x`) is the
block's first line and stays its title line. `BlockRegions::headline_end` records the headline's end only
where it is not the end of the first line after the leading trim, so empty
regions stay shared. A nonempty headline owns the rest of its line when only
blanks follow (lsdoc ends a bare `TODO ` before them; a CRLF page keeps each
line's CR), so a row never splits the title line. A whole document has no
headline; its page rows keep the first physical line as the title line.
Planning written or hoisted where that position is the block's first byte (a
block without title text) goes after an empty first line: Logseq reads a
block's first line as its title and takes no date from it. Enter at the start of such a date line keeps the empty
first line.
OG reference for title placement: `og-1.0.0` at
`680b371f0f53968adf678759e9bfd5cb7ea5790c`, `block-content/has-title?`,
`property/insert-property` and `text/add-timestamp`.

A bare marker title (`TODO` with nothing after the marker) is a task when
only property, planning or LOGBOOK rows follow it, or a LOGBOOK follows
anywhere: the shared parse boundary (`tine_text::BlockText`, its `restore_bare_task`)
decides it, so adding or removing those rows never changes the header. Blank
lines beside the rows do not count (removing the last row leaves a task). The
repair asks lsdoc for the headline's source up to the title word (so a CRLF
bare task reads as its LF twin, and `# TODO` stays a heading) and reparses only
that, and only when lsdoc did not already see the word at the end of input.
Body text after a bare title stays text, as in Logseq (REG-BARE-TASK-HIDDEN-ROWS).
Logseq reference: `6e7afa8eb040686ff057156ee877193b581dd369`,
`src/main/frontend/util/block_content.cljs` `has-title?`,
`util/property.cljs` `insert-property`, and `util/text.cljs` `add-timestamp`.

The task filter and supplemental state columns use the task vocabulary order from
tine-text. Its closed-marker set supplies the query, carry and checkbox readers.

Raw identity, logbook and repeater APIs require a format. Published anchors,
block-reference targets and referrer links thread the document block's format.
Visible-body labels and export projections also require that source format;
unloaded pages use the existing inventory's physical owner and the same
`tine_base::format::Format::from_path` rule as native code, without another read.
Native reference and query groups carry the format of the file that supplied
the row. Result bodies, titles and breadcrumbs use that format before the
source page loads. Frontend search groups can supply a path for format lookup.
When neither is supplied, the renderer looks up the source by page name.
Retained text stays visible as plain text while its format is unknown.
Markdown ATX label stripping applies only to Markdown. Rename planning and
validation classify file extensions through `Format::from_path`, including
mixed-case Org extensions. Clock edits take previous and next raw buffers at
the shared logbook boundary; previous marker recognition retries the title
line when a bare marker is followed by metadata (GH #741, L3-07).
Main initializes the frontend parser before rendering. Capture can paint its
seeded empty editor during initialization; Block defers durable identity and
reference-count reads until ready. Synchronous structural calls require init.
The bounded AST cache retains regions from the same parse bundle. Parser
traps quarantine the block as literal; structural edits refuse quarantine.

Backspace-at-start and Delete-at-end share `outline::merge` in Markdown and Org,
on routed pages and journals (F2, D-20261026-F2). The survivor keeps its hidden
properties and clocks and takes the absorbed clocks before its own; absorbed hidden
properties are dropped.
An absorbed durable ID transfers with `IdTransferred` only when referenced and
the survivor has no ID. An unreferenced absorbed ID is dropped. The frontend
uses the existing graph reference-count index, including block refs and embeds;
an unavailable or cold count conservatively treats an absorbed ID as referenced.
When both blocks have IDs and the absorbed one is referenced, merge refuses
`referenced_identity` without mutation, keeping both targets resolvable. OG
`delete-block!` / `delete-concat` at `6e7afa8eb` instead replace the survivor UUID
and `update-block-refs` rewrites its graph-wide referrers; Tine's page-local merge
cannot perform that rewrite. Keeping the clocks differs from OG's
`move-to-prev-block`, which drops them; both of Tine's entry methods keep them.

Editor literal decisions are the parser's, asked through this door and never recomputed from
content (I-12). Typography adds no parse to ordinary input handling: a parse (`inlineLiteral.ts`,
cached per text) runs only once a replacement trigger such as `->` has completed, to ask whether the
range is literal, and counts a span still being typed (an unclosed backtick or Org `~`/`=`) as literal
by asking lsdoc about the text with the closer spliced in. The same answer gates list continuation
(`blockParts.listLineAt` via `literalBlockOfLine`), the checkbox toggle, pasted-text
paragraphs (`pastedPlainBlocks`) and live reference counting at paste; `$$` display-math state
(`fences.ts`) skips literal `$$`, and the block-reference and tab labels read property lines and
inline markup through `splitProps` and the inline AST. One memoized property split supplies editor
value and commit. The pre-existing facet renderer still makes one cold parse per changed raw: with
a 2,000-block page loaded and the edited Block mounted, 200 typed characters produce 200 cold parses
in prose and code, with zero additional cold parses from typing itself. This probe does not mount the
complete virtualized Page.

The classic block editor keeps code wrappers editable (GH #879). Block entry outside a
code payload, including sibling merge and arrow navigation, opens raw source.
Entering a payload opens its reversible body view; Escape, boundary arrows or
Backspace at its start return to raw source without rewriting the block. Empty
code payloads retain the existing Backspace deletion gesture. Raw whole-block
editing stays raw as the caret moves through the payload. Both modes use
visible-source caret coordinates for history and the existing guarded save path.
Markdown and Org, desktop and touch layouts share this boundary; calculator
blocks retain their specialized editor. OG reference: `og-1.0.0` at
`680b371f0f53968adf678759e9bfd5cb7ea5790c`, `block-content-or-editor`,
`move-to-prev-block` and `extensions/code.cljs` `render!` (Escape).
The default CodeMirror editor retains its existing standalone body-first
entry policy in this merge. Escape reveals its source; the other standalone
source-entry paths remain a follow-up.

Fence and property recognition are done: code containers come from `literal_blocks`/`open_fence`
(`fences.ts`), property lines and hidden-property split/reattach from `properties` (`splitProps`).
Both editors give an active `[[`, `((` or `#` trigger its usual reference search inside a
Markdown property value. An inline parse of the authored line selects the reference enclosing the caret
and retires markers inside references the caret has left. Parser-owned URL and link destinations,
inline code, math and escaped markers keep the reference picker closed. Markdown and Org each
use their own parse. A Markdown-style destination in Org can contain a real Org reference.
The shared, cached block regions cover multiline code and math. Reference detection consults them
on later lines or on a first line with a possible unclosed literal opener and another line below.
Outside a reference, a fresh tag can offer its picker and the ordinary property-value rules apply.

For a closed same-line reference, lsdoc also parses from the title start through the end of the line.
A pick replaces through the closer if no non-plain node in that parse overlaps the range from the
caret through the end of the closer. Literal brackets and escapes can be plain. A construct can span
the caret or extend beyond the closer and still overlap the range. In these cases and
for unfinished `[[`, `#[[` or `((`, the pick inserts a complete reference through the caret
(D-20261119-P853C, FORK-853b). Page search uses the whole title when a pick replaces the whole
reference (GH #888). Other queries use the prefix through the caret. Bare tags replace through
the caret. A block pick captures the buffer and replacement range when accepted. Insertion after
the target ID publishes uses that range while the editor, picker and buffer still match.
Reference detection uses at most two inline parses, each bounded by the caret line's byte length,
and only the authored-line parse for an unfinished reference. A block region cache miss parses the
block once. Detection performs no file or IPC operations.
Both editors ask `properties.ts` for Markdown value positions through the existing
accepted-property-line parser; only then does autocomplete split comma-separated
query spans. Typing and pasting (including typing inside an existing value) share
this answer, with the existing parser-owned fence exclusion; moving the caret alone
never opens value suggestions, as in OG. A value session reads only that
key through `CompletionValues(key)`, without requiring a name session; pending
read subscribers refresh their current query when the answer arrives. Failed
reads cache nothing. Intentional difference from OG `6e7afa8eb`
`handler/editor.cljs:2211-2226`: OG starts values only after choosing a property
name. Org drawers retain OG's absence of a value trigger.
Retained outside this door, pending native doors: the Org drawer extents used when a page-property
removal empties a drawer (`text/properties.ts` `pagePartsWithProperty`), the bullet grammar of
captured (typed or pasted in Quick Capture), HTML-pasted and copied outlines (`parse_flat_paste`, `clipboard.ts` `outlineToHtml` cannot see a fence that
follows a bullet marker), and the leading-ATX/list-marker grammar of a bare list-prefix line
(`format.ts` `trimBlockTrailingSpace`). The empty-card separator fix is included. Copy projection
preserves a final raw newline, including the seven manager-approved corpus exceptions.

Display-math Enter state excludes parser-owned trailing whitespace when deciding
whether a closing delimiter is interior to a literal range (#862). Completed
math therefore permits the next outline block even when prose follows it.
The approved #278 difference from OG remains: Enter inside open display math
inserts a newline. Escape from a projected code body saves through the existing
editor commit, then reveals editable raw source at its end for the rest of that
editing session (#865, OG `extensions/code.cljs` `render!`). The next Escape
uses ordinary raw-editor block selection. Both Markdown and Org use this owner.

Unit cost: no new persisted record, index or transport. Edits are bounded to one
block; an edit of an existing row on cached regions needs zero ownership parses, a
new row the parses its place asks for, raw entry points one more, and changed debug
edits add a preservation reparse. No page/graph parse.
Publication's format-bearing raw identity lookups currently parse once per call;
they do not reuse the already-parsed document block's regions.

Guards: `block_region_ratchet.rs` and `blockRegions.guard.test.ts` ratchet existing
structural recognizers outside the door. Native/wasm parity shares an 800-fixture
matrix; `block_regions.rs`, `region_edit_regressions.rs` and
`editor/regionUI.test.tsx` exercise edits, byte preservation and typing costs.
