# Command-line output contract

What `tine status`, `tine page show`, `tine journal`, `tine block show`, `tine refs`,
`tine search`, `tine query` and `tine pages` print, and what each JSON field means.
Source of truth for the payloads is `crates/tine-owner/src/verbs.rs` (and the two
`status` producers in `lease.rs` and `serve.rs`); the text rendering is
`crates/tine-owner/src/terminal.rs`. `src-tauri/src/owner/output_tests/mod.rs` reads this
file and compares it with both, so a field added to a payload without a row here, or a
row here that no payload carries, fails the build. Protocol, framing and handover are
in `tine-agents/specs/campaigns/2026-10-cli/PROTOCOL.md`; this file owns the *content* of
`ok` replies and of errors.

Standalone publication commands use plain text: `tine export static GRAPH --output PARENT`
prints `Published N pages to PATH` on success. If public-page selection publishes zero pages,
stderr also explains that no publishable page has `public:: true` and names `--all-pages` as the override.
This warning keeps the successful export status (exit 0).

Static, live and query exports copy at most 1 GiB of attachments, or
`--attachment-limit-mib`; a file that does not fit is named on stderr (exit 1)
and nothing is written.

Static, live and query exports include comment threads by default. `--no-comments`
omits complete threads and leaves their body hosts intact. Static HTML labels
included comments as annotations (author/date where known); the live viewer uses
the app's margin. Query export also reads the definition's `tine.comments:: false`;
the CLI flag excludes comments for that run without editing the definition.

`tine export query GRAPH ('((UUID))' | --query TEXT | --page PAGE) [--name NAME] [--force]` uses the same
plain-text success line and warning/recovery reporting. It publishes the selected
query's result pages into `published-queries/<folder>/` through the shared
query publisher in the graph's existing app or headless owner (starting one when needed).
Unknown UUIDs, non-query blocks, multiple queries and existing
output without `--force` exit 1 with an explanation on stderr. A bare UUID is
also accepted. Sheets retain the documented CLI plain-outline rendering.

Exactly one source is required; missing or conflicting sources exit 2 before
contacting an owner. Inline `--query` requires `--name` and accepts the complete
argument of `{{query …}}`: OG simple queries or advanced queries, selected by
the shared Rust macro-query discriminator (no TQL auto-detection). It has no
host page or block properties. `--page` resolves names exactly as `page show`
(case, aliases, namespaces and journal titles), then selects the first
parser-recognized query in depth-first document order: parent before children,
siblings in authored order, first query within a block. It does not follow
embeds; code and properties count only when the body parser recognizes a query.
A page without a query exits 1. Page selection uses the query's title, else
`Query PAGE` with the resolved page name; UUID naming remains `Query UUID`.
The selected block retains its properties and host context. All sources share
the publisher's validation, privacy rules, refusal and recovery behavior.

Source resolution adds no durable writes. Inline input costs O(text bytes);
page lookup uses the existing bounded name resolver, file inventory and named
corpus, then O(page bytes) parser work up to the first query, without visiting
unrelated pages. UUID resolution retains its indexed candidate-page cost.
Each invocation sends one publication verb after owner discovery; query
evaluation, review and output retain the shared publisher's cost bounds.

## One payload, two renderings

- The owner's reply to a verb is `{"id":…,"ok":<payload>}` or `{"id":…,"error":<body>}`.
  `tine --json` prints `<payload>` as is, on one line of stdout. Without `--json`
  the same payload is rendered as text. There is no second result type: the text is
  derived from the payload, and it may be shorter than the payload but must never
  read as more complete than the payload says it is.
- **Disclosure fields** are the payload fields whose value tells the reader that the
  answer is partial, approximate, refused or reinterpreted. Every disclosure field
  that is set must show up in the text output. They are marked `yes` in the
  *disclosure* column below, and `output_tests` renders each one set and checks the
  text says it (by the value it carries, not by exact wording).
- Every payload has `"schema":"tine.cli/1"` and a `kind`. A reader ignores fields
  it does not know (PROTOCOL §2.4); a field's meaning changes only with a new schema.
- Where a payload embeds an existing DTO the Rust type is named and its fields are
  not copied here; the rows beneath *Read by the text output* list the DTO fields the
  text rendering depends on, and the test checks they exist in a real payload.

Column *presence*: `always` (present, never null), `nullable` (always present, may be
`null`), `optional` (omitted when it does not apply).

Request lines other than `block.edit`, `block.add`, `block.prop`, and `page.prop` are limited
to 1 MiB, including ignored fields. Oversized requests answer `frame-too-large`,
`admitted: false`, and close the connection before dispatch, even for status.
Those four text verbs retain the `8 × MAX_PARSE_BYTES + 1 MiB` envelope.
Because JSON permits `verb` after `args`, framing initially uses the larger
envelope for every request; the non-text limit is checked after decoding.
This does not reduce the framing allocation bound.

### Spelling: `rev` and `revision`

Two different things, two names, used the same way in JSON and text:

- `rev` is the **content revision**: a hash of the page file's bytes, the string the app's
  guarded save compares (`FileRev`). Spec A4's `--rev` is this one. The text output prints it
  as `rev`.
- `revision` is the **host version**: `{incarnation, version}` of the page *as the page
  host holds it*, informational and scoped to one host incarnation. `null` for a page the
  host does not hold. It is never a save guard and the text output does not print it.

## Verbs

### `owner.status`

`tine status`. Answered without admission, so it also answers while the owner is busy or
stopping. Produced by the app's lease (`owner: "app"`) and by `tine serve` (`owner: "serve"`).
Kind `status`.

| field | type | presence | disclosure | meaning |
|---|---|---|---|---|
| `schema` | string | always | no | `"tine.cli/1"` |
| `kind` | string | always | no | `"status"` |
| `owner` | string | always | no | `"app"` or `"serve"`: which process owns the graph |
| `graph` | string | always | no | the canonical graph root |
| `pid` | integer | always | no | the owner's process id |
| `version` | string | always | no | the owner's Tine version |
| `state` | string | always | no | `serving`; `busy` (stopped admitting, not yet stopping); or the stop's progress text (`stopping`, or `retrying: <reason>` while a stop waits to write a crash draft). Treat any other value as progress text |

### `page.current`

`tine page current` asks the selected graph's running owner for the active pane
of its most recently focused window, whether or not Tine has OS focus (the
asking script's app usually does). Graph selection follows `page show` (`--graph`, `TINE_GRAPH`,
or the working directory). It never starts `serve`. Like `page show`, it uses
the endpoint's ordinary admission gate and can return `busy` during handover.

Kind `current-page` exits 0. Text prints the name, page URL, then the block URL
when present, each on its own line. JSON carries the same fields. Only the
block in edit mode with focus inside its occurrence in that pane supplies `block_url`; selection alone
does not. In Journals, that editor identifies the displayed journal day, including
when it edits a block embedded from another page. Without one,
Journals is a view rather than a page. Zoomed page routes still identify the page.
All Pages, search, PDF and other non-page panes have no current page.

Kind `no-current-page` is an ordinary answer on stdout, exiting 3. Text includes
its reason: `no-owner-endpoint` (no endpoint for the selected graph),
`no-focused-window` (a headless owner: no graph window), `not-page`, or `journals`.
A frontend that fails to answer within 5 seconds
returns `busy` on stderr; it is not reported as an absent page.

Page URLs are `tine://page/NAME?graph=UUID`, made by the same `pageLink`
producer as Copy Tine link. Before asking a graph window, the owner obtains the
UUID through `Store::ensure_link_identity`: one bounded identity read, or a
one-time guarded create of `logseq/tine-graph-id` when missing. If that fails
(including a read-only graph, refused publication or malformed existing identity),
the command returns the existing `internal` error (`cli-write-failed`, exit 1),
with the cause on stderr and no page payload. A failed publication may have left
the complete identity visible; retry reuses it. An unqualified page link would
open the active graph rather than reliably naming the requested graph. `block_url` is
`tine://block/UUID` for the editing block's authored `id::`, the address Copy Tine link
gives a block, and is null for a block with no authored `id::` (including one just inserted
or loaded without one): its runtime id changes at the next load, so a saved link would
silently stop resolving. The verb never writes an `id::`; Copy block ref or Copy Tine link
on the block does that explicitly.

The operation's lower bound and implementation are one owner request/reply and
one frontend question/answer, O(name + URL bytes + bounded identity I/O).
After ordinary CLI endpoint discovery, a graph-window request reads only the
small identity (at most 128 bytes) through its existing bounded metadata checks;
the first request creates one 37-byte file through the guarded transaction
(temp, fsync, no-replace publication where the file system honours it, lock). Repeated requests only read it.
There are zero other graph reads, writes, stats, fsyncs or renders. A missing
owner/window returns absence without identity work. There is no
cached route: the frontend reads its existing focused-window/pane state once, and
the authored `id::` from the block's loaded text.
The existing owner hello exchange remains part of connection setup: including
it, a successful invocation has two owner socket round trips and one frontend
question/answer. Only one owner verb is sent. A test pins the question and answer
counts, one identity read per request and exactly one create across repeats,
zero other store work and a 50 ms budget per request below the socket
(`owner::window::current_page_tests`), and the real-app journey pins one
`owner_current_page_answer` per invocation and a 1.5 s median for the whole command.

| field | type | presence | disclosure | meaning |
|---|---|---|---|---|
| `schema` | string | always | no | `"tine.cli/1"` |
| `kind` | string | always | no | `"current-page"` or `"no-current-page"` |
| `name` | string | optional | no | current page's displayed name; present on `current-page` |
| `url` | string | optional | no | graph-qualified page URL; present on `current-page` |
| `block_url` | string or null | optional | no | focused editor's block URL; present on `current-page`, null without an editor or without an authored `id::` on its block |
| `reason` | string | optional | yes | why there is no page; present on `no-current-page` |

### `page.show` / `journal`

`tine page show NAME`. The page as the page host sees it: a held page's buffer (unsaved text
included), else its file. Kind `page`. Errors: `not-found`, `ambiguous` (an alias of several
pages, `detail.candidates`), `too-large` (over the 64 MiB parse bound), `busy`. A name that several
files claim reads the file that owns it (`id` says which), as the app opens it; a write to that name
refuses (see *Writes*).

`tine journal [DATE]` answers the same payload, kind `journal`. `DATE` is `YYYY-MM-DD`,
that day in every graph; `today` or `yesterday`; or a day as the graph's journal titles or file names
spell it. Absent means today. `--journal=DATE` reads the same, and also an offset such as
`--journal=-7d` (`tine journal -7d` is an unknown option). Errors
add `bad-args` for an unreadable date, and `not-found` when that day has no file.

The fields of both:

| field | type | presence | disclosure | meaning |
|---|---|---|---|---|
| `schema` | string | always | no | `"tine.cli/1"` |
| `kind` | string | always | no | `"page"` or `"journal"` |
| `id` | string | always | no | the page's graph-relative file path, e.g. `pages/a.md`; the exact disk spelling |
| `rev` | string | always | no | content revision of exactly `text` (see above) |
| `revision` | object | nullable | no | host version; `null` when the host does not hold the page |
| `revision.incarnation` | integer | optional | no | the host incarnation the version belongs to |
| `revision.version` | integer | optional | no | the page's version within that incarnation |
| `read_only` | string | nullable | yes | `null` for an editable page; else the reason the file cannot round-trip safely, so Tine will not write it |
| `text` | string | always | no | the page's bytes as UTF-8 (exactly what `rev` hashes); at most 64 MiB. A page whose bytes are not valid UTF-8 produces no payload at all (see *Pages the parser refuses* below), so `text` is never a lossy reading |
| `page` | `tine_index::model::PageDto` | always | no | the parsed page: name, kind, title, pre-block, root blocks (`BlockDto`), format. Its own `rev` (nullable) and `read_only` (boolean) restate the two fields above |

Read by the text output: `page.name`, `page.pre_block`,
`page.blocks[].raw`, `page.blocks[].children`, `page.blocks[].properties`.

For `page.show` on an indexed file, `page.name` is its name in the view used to resolve the
read, including when the request used an alias or different capitalization.
The current bytes can already declare a different title before the index
observes it. Keeping the indexed name makes handles address the file read;
`text`, `rev`, and the parsed title still describe the current bytes.

**Pages the parser refuses.** `page show` and `journal` parse the page's bytes before they build
the payload, and the store's parse validation refuses bytes that are not valid UTF-8, an outline
nested deeper than 128 levels, an Org headline nested deeper than 128 levels, and (as
`too-large`) bytes over 64 MiB. A refusal other than `too-large` has no error code of its own
today: the reply is `internal` with the diagnostic id `cli-store-failed` and the message
`cli-store-failed: Undecodable` (exit 1), and no `text` is returned. A journal file containing
`- \xff` is the pinned example. Naming a page that is not in the graph's page index is
`not-found`, not this error.

### `block.show`

`tine block show UUID`. A block and its descendants by its persisted `id::` UUID (runtime ids are
not accepted). Kind `block`. Errors: `bad-args` (not a UUID), `not-found`, `too-large`.

The preview is **bounded**: at most 2,000 nodes (the block itself counts) and a byte cap of
32 MiB minus 4 KiB, whichever is reached first; each node is charged its estimated projected size
(id, text, properties, tags, breadcrumb and a fixed overhead), as the index charges it. The request's optional `max_nodes` lowers the
node bound (clamped to 1..=2000); `tine block show` does not send it. `truncated` counts the
nodes left out; with a budget too small for even the root the block list is empty and
`truncated` is the whole subtree.

| field | type | presence | disclosure | meaning |
|---|---|---|---|---|
| `schema` | string | always | no | `"tine.cli/1"` |
| `kind` | string | always | no | `"block"` |
| `block` | `tine_index::model::BlockPreview` | always | no | the subtree and its truncation count |
| `block.group` | `tine_index::model::RefGroup` | always | no | the source page name and kind, and the subtree as `blocks` (one root `BlockDto` with its `children`); each block also carries its page-absolute `handle` when the page could be read (see *Text output*) |
| `block.truncated` | integer | always | yes | nodes omitted by the 2,000-node or byte bound; `0` = the preview is complete. The text output says how many were omitted |

Read by the text output: `block.group.page`, `block.group.blocks[].raw`,
`block.group.blocks[].children`, `block.group.blocks[].properties`, `block.group.blocks[].handle`.

### `refs`

`tine refs TARGET [--block]`. Linked references to a page, or (`--block`, `TARGET` a persisted
`id::` UUID) to a block. Kind `refs`. Errors: `bad-args` (`--block` with a non-UUID), `too-large`
(the reference set is over the result bound: 20,000 rows or 32 MiB; nothing partial is returned).

| field | type | presence | disclosure | meaning |
|---|---|---|---|---|
| `schema` | string | always | no | `"tine.cli/1"` |
| `kind` | string | always | no | `"refs"` |
| `target` | string | always | no | the page name or block UUID asked about, as given |
| `block` | boolean | always | no | whether `target` is a block id |
| `groups` | array of `tine_index::model::RefGroup` | always | no | referring blocks grouped by source page. A group's `evidence` (bounded matched occurrences, with its own `truncated`) is highlight data only; the text output prints no evidence, so it is not a disclosure |

Read by the text output: `groups[].page`, `groups[].blocks[].raw`, `groups[].blocks[].children`,
`groups[].blocks[].properties`.

### `search`

`tine search TEXT [--pages N] [--blocks N]`. The graph search, run exactly as the app's search
box runs it. Kind `search`. The payload is `tine_index::query_plan::QueryExecution` with
`schema` and `kind` added. Limits: `pages` defaults to 20 and is clamped to 500, `blocks`
defaults to 50 and is clamped to 5,000; a request over the clamp is answered at the clamp, and
`has_more` is what tells a reader a limit cut the list. A limit of `0` switches that category
off: the engine does not search it, so its `has_more` is `false` and the hits hold none of it.

| field | type | presence | disclosure | meaning |
|---|---|---|---|---|
| `schema` | string | always | no | `"tine.cli/1"` |
| `kind` | string | always | no | `"search"` |
| `hits` | array of `tine_index::query_plan::QueryHit` | always | no | page and block hits, tagged by `entity` (`page`, `block`), in the engine's order (each category's sort comes before its limit) |
| `diagnostics` | array of `QueryDiagnostic` | always | yes | query parsing or execution problems (`code`, `message`); the text output prints each |
| `explanation` | object | always | no | the declarative explanation tree of the search |
| `has_more` | object | always | no | whether limits cut each category |
| `has_more.pages` | boolean | always | yes | `true`: more page hits existed than the page limit returned. `false` means the list is complete **or** the category was switched off with `--pages 0` (not checked) |
| `has_more.blocks` | boolean | always | yes | `true`: more block hits existed than the block limit returned. `false` means complete **or** switched off with `--blocks 0` (not checked) |
| `cancelled` | boolean | always | yes | the search was cancelled and no partial results are returned. `tine search` names no cancellation lane, so nothing replaces its search and this is `false` today; the field is kept because it is part of the DTO and the text prints it when set |

Read by the text output: `hits[].entity`, `hits[].display_text`, `hits[].page`.

### `query`

`tine query TEXT [--tql]`. Runs the query text a `{{query …}}` macro holds (Logseq simple or
advanced form, decided by the one Rust discriminator) or, with `--tql`, a `{{tine-query …}}`
macro's text. Semantics are the query engine's and D-18's; nothing here decides what a form means.
Kind `query`. The payload is `tine_index::query::QueryResult` with `schema`, `kind` and, when
present, `og_hint` added. Errors: `bad-args` when the query does not parse (`detail.diagnostics`
holds the parser's diagnostics; an advanced form is not refused here, it runs and reports), `too-large`.

| field | type | presence | disclosure | meaning |
|---|---|---|---|---|
| `schema` | string | always | no | `"tine.cli/1"` |
| `kind` | string | always | no | `"query"` |
| `anchor` | string | always | no | `"block"` (rows are `groups`) or `"page"` (rows are `pages`) |
| `groups` | array of `RefGroup` | optional | no | block-anchored rows, grouped by page |
| `pages` | array of `tine_index::query::PageRow` | optional | no | page-anchored rows: `path`, `name`, `kind`, `journal_day?`, `properties` |
| `diagnostics` | array of `Diagnostic` | always | yes | the query's enabled and disabled diagnostics (`message`, `kind`, `disabled`, `suggestions`, `span?`); a non-disabled one means the query returned nothing. The text output prints each |
| `report` | `QueryReport` | always | no | what an advanced form ran and ignored |
| `report.ran` | array of string | always | no | the clauses of an advanced form that ran |
| `report.ignored` | array of string | always | yes | the clauses of an advanced form that could not be run. Execution is all-or-nothing: any ignored clause means the whole query returned nothing |
| `report.supported` | boolean | always | yes | `false`: the advanced form was refused whole (rows are empty); `true` for every simple and TQL query |
| `total` | integer | always | no | matches counted (blocks for a block-anchored query, pages for a page-anchored one). With `exceeded` false it is the number of block roots (summed over `groups`) or pages returned; once `exceeded` is true it also counts matches the bounds dropped, so it can be larger than what the payload holds |
| `matched_total` | integer | optional | no | the exact complete stored match count, when the producer proved one |
| `statistics` | `QueryStatistics` | optional | no | aggregates the query asked for; not printed by the text output |
| `exceeded` | boolean | always | yes | the result hit the engine's row or byte bound and the list is incomplete. The text output says so |
| `og_hint` | `tine_query::wire_parse::OgQueryHint` | optional | yes | D-18's on-query cue, present only for a valid Logseq-syntax query that is left with no condition: `bare` lists the bare `(task)` / `(priority)` heads that added none (empty when the query is simply empty, e.g. `(and)`), `no_conditions` says nothing is left, and `rewrites` lists the explicit forms on offer. The text output names the bare heads and prints each rewrite's text |
| `og_hint.bare` | array of string | optional | no | `task`, `priority` |
| `og_hint.no_conditions` | boolean | optional | no | nothing is left, so the query shows nothing |
| `og_hint.rewrites` | array of object | optional | no | one per explicit form on offer |
| `og_hint.rewrites[].rewrite` | string | optional | no | `open_tasks`, `any_task` or `priorities` |
| `og_hint.rewrites[].query` | `Query` | optional | no | the rewrite as an IR query (the DTO's own field) |
| `og_hint.rewrites[].text` | string | optional | no | the rewrite printed as a Logseq query by the existing OG printer; `null` when the OG syntax cannot say it. Added by the CLI payload, not part of the DTO |

Read by the text output: `groups[].page`, `groups[].blocks[].raw`, `groups[].blocks[].children`,
`groups[].blocks[].properties` (block-anchored) and `pages[].name` (page-anchored).

### `pages`

`tine pages [--namespace NS]`. Existing pages (files), optionally those at or under a namespace.
Aliases and reference-only names are not listed. Kind `pages`.

| field | type | presence | disclosure | meaning |
|---|---|---|---|---|
| `schema` | string | always | no | `"tine.cli/1"` |
| `kind` | string | always | no | `"pages"` |
| `namespace` | string | nullable | no | the filter as given, or `null` |
| `pages` | array of object | always | no | one object per page |
| `pages[].name` | string | always | no | the page's display name (decoded from its file claim) |
| `pages[].id` | string | always | no | the graph-relative file path |
| `pages[].journal` | boolean | always | no | whether it is a journal page |

Read by the text output: `pages[].name`.

### `owner.yield`

Not a read verb: `tine serve --stop`, and the app's handover. Its success payload is
`{"schema":"tine.cli/1","kind":"yield","yielded":true}`, sent while the owner still holds the
lock. It is produced by `serve.rs` and exercised by the handover tests, not by `output_tests`.

### Writes: `block.add` / `block.edit` / `block.prop` / `page.prop` / `block.move`

`tine add`, `tine edit`, `tine prop set|remove`, `tine move`. Every write goes through the graph's owner and
the page host's guarded save, the path the app's own edits use: the owner first saves any text typed in a window
holding the page, then reads the page, resolves the command's blocks against what it read, plans the new bytes,
checks they read back as the intended outline, and writes. Commands writing one page through one owner take
turns, so they never race each other: parallel writes that name no revision land, in some order, while `--rev`
and a handle are checked against the page as it stands at that command's turn. Turns follow the order commands
reach the line; a `--run` write reaches it only after the graph's run lock, whose waiters have no order, and
`page rename`, `page delete` and a command that creates its page by name (`add --page`, `page create`, when
nothing claims the name yet) take the whole graph's turn and resolve their name in it, so two spellings of one
new page (`Foo`, `foo`) are one page and the later command writes to the first's file, still in the graph's
turn it holds. A write to a page that exists when the command names it takes only that page's turn. If something outside
the owner's commands changed the page in between (someone typed, an editor, Syncthing), the write re-reads and
re-resolves once; a second change is `stale`. A write still in line after 45 seconds is `refused`, reason
`page-busy`, nothing written (other writers behind a wedged or very slow one). The 45 seconds cover the line
only: a `--run` write's wait for the run lock, or a write that got its turn late and then ran long, can pass the
client's 60-second reply wait, which reports `uncertain` while the owner finishes the write. A client that exits
or is killed while its write stands in line does not cancel it: the write can land up to that wait later. Writes are never retried by the client.

- **Blocks** are named by a **handle**: `PAGE/POS~FP` as a read prints it (see "The text outline"), or a block's
  `id::` UUID (graph-wide). The position is used when its fingerprint still matches; otherwise the one block on the
  page with that fingerprint; otherwise `stale`. A bare `PAGE/POS` (no fingerprint) is accepted only with `--rev`.
- **A page name several files claim** (CLI-DUPNAME, D-20261103-CMA): every write that names its page, by a
  handle's `PAGE/`, by `--page`, by `--journal` (a day with a Markdown and an Org file, say), or by an `id::`
  UUID on such a page, refuses `ambiguous` and writes nothing. The message and `detail.candidates` name every
  file (the owning file first); `detail.admitted` is `false`. `page rename` and `page delete`
  refuse `ambiguous` with the app's message, their files in path order. In-scope threat: sync delivery or an
  external editor leaving two files that claim one name (a conflict
  copy, a case twin, a `title::` collision); a write to the owning file would edit one twin while the agent never
  learns of the other. Recovery: resolve the duplicate in the app (merge, or rename or remove one file), then
  retry. Reads keep answering the owning file.
- **`--rev REV`** (required for `block.edit` supplying a parsed LOGBOOK drawer; otherwise optional):
  write only if the page is still at that rev; else `stale` with the
  current `detail.rev`.
- **`block.add`**: `--under|--after|--before BLOCK`, or `--page PAGE` (created when absent), or `--journal`
  (today) / `--journal=DATE` (created when absent); content `-` reads stdin. A `PAGE` that is a date in the
  graph's journal format (`2026_11_02`, `2026-11-02`, `Nov 2nd, 2026`) and that no ordinary page, journal or
  alias claims is that day's journal, created under `journals/` as `[[PAGE]]` is in the app
  (`JournalFormat::absent_link_is_journal`, the rule `WholeGraph::link_target` uses), never a second file under
  `pages/`; an ordinary page file with exactly that name keeps its own file (D-20261107-KD, where OG would
  count that file as the same page as the journal: `convert-page-if-journal-impl`). Content is a page fragment in the
  page's format (Markdown `- ` or Org outline). By default, every created block gets `tine.author::` (from `--author`, else
  `TINE_AUTHOR`, else `agent`); edits add one only for an explicit `--author`. Names are trimmed for both block attribution and run commits. An explicit blank `--author` is refused; blank or whitespace-only `TINE_AUTHOR` counts as unset. An anchor without `id::` gets one in the same write. A
  `((uuid))` that names no block is refused `broken-ref`.
  When `--under` targets a comment or any descendant of its thread, each
  inserted fragment root also gets a creation-only UTC minute `tine.date`;
  its body descendants get no implicit date (D-20261108-MC5). Ordinary outline
  insertion gets no date. Existing threads and their nesting stay unchanged.
  When creating a page, a properties-only leading pre-block, or qualifying first Markdown
  properties-only bullet, becomes the page header. It receives no implicit `tine.author`;
  outline blocks still do unless `--no-author` is set. Existing pages keep add's outline-insertion behavior.
- **`page.prop`**: `tine prop set --page PAGE KEY VALUE` / `tine prop remove --page PAGE KEY`,
  or `--journal` / `--journal=DATE` instead of `--page`. Exactly one page/journal target is
  required; the page must already exist. Wire args: `page` or `journal`, `key`, `value`
  (null removes), optional `rev`, `run`, `author` as for block writes. Uses the app's page-property
  editor: give every line of the property the value in place (a value it already has writes nothing), prepend new keys,
  preserve other properties and preamble prose. Markdown writes `key:: value`; Org writes
  `#+key: value` for a new key and preserves existing drawer/directive placement.
  Blank values remove, as in the app. Tags, alias and title use the existing page identity rules.
  A title that would give the page another name, set or removed, is refused (`renames-page`): links follow only
  `page rename`, which the message names with both names filled in, quoted to be pasted (on Windows, where PowerShell
  and cmd share no quoting for `"`, `$`, `` ` ``, `%`, `!` or `\`, a name with one of them is given in the text and the
  command says `OLD NEW`). A title that changes no name, or stands on a
  day, is written. The same holds for every other write of an existing page, such as `edit` of a bullet that names it.
  No implicit author property is added (including with `--author`, which still names run commits).
  Reply kind `written`, with `blocks: []` and `more: 0`: a header has no outline handle.
- **`block.edit`**: the text replaces the block's text. Every accepted property the text does not name (OG hidden
  built-ins including SRS keys, graph-configured hidden keys, editor-hidden `tine.author::`, and visible ones such as
  `status::`, `src::`) is kept byte-exact; children are kept too. The app also retains editor-hidden `tine.author::`
  byte-exact when editing ordinary blocks; the run's first author chip stays visible and offers **Remove author** in its menu
  ([author-mark display contract](author-marks.md)).
  OG reads `tine.author::` as an ordinary property; its file syntax is unchanged.
  Removing a property from the CLI takes `tine prop remove`. This is an
  intentional difference from typing in the app, whose editor buffer owns visible properties, and from OG, which
  has no command line (#840, D-20261101-CLIE). A block whose parse failed is refused (`refused:kernel`): the
  in-scope threat is malformed input, where properties cannot be told from text.
  Raw text returned by reads may be submitted directly: an explicitly supplied primary property replaces
  the retained row with the same normalized key, so a read-then-edit never adds a second copy. This also
  permits an explicit new value for an ordinary property. The first nonblank authored ID wins,
  including legacy Markdown drawers. A replacement that changes the existing sequence of ID rows
  after reattachment is refused before writing (`reason: identity-change`). Keep visible drawers
  in the submitted text. The in-scope threat is
  malformed agent input, such as submitting another block's raw text or mistyping its UUID.
  A single primary ID compares after trimming, ignoring ASCII letter case, as block-handle resolution does.
  Keep multiple rows verbatim. A block without ID rows may receive one, even when its body
  contains a non-primary lookalike. A property-looking line inside a fence is text: it neither replaces
  metadata nor counts as naming a key.
  `--author NAME` on the command line sets `tine.author::`, replacing a retained or supplied one and adding one
  to a block without it. An empty name is refused (`refused:kernel`, malformed input). `TINE_AUTHOR` alone names
  the run's commits and leaves `tine.author::` alone on edits (on adds it names new blocks by default): set once for a session, it would overwrite people's attribution
  on every edit.
  Text-only edits preserve the source position and order of hidden rows and LOGBOOK when that keeps
  property ownership and creates no more property groups than canonical placement. Otherwise the join
  restores canonical placement so OG can read the retained properties, including repairing earlier split groups.
  If the supplied text contains a parsed LOGBOOK drawer, that drawer replaces the retained one; fence lookalikes
  remain ordinary text. A marker change writes the logbook as the app does.
  Clients supplying a parsed LOGBOOK drawer must pass `--rev` from the read that supplied it; otherwise the
  owner refuses before saving (`refused:revision-required`, exit 6, `admitted: false`), saying to reread and
  pass `--rev`. This applies to UUID and fingerprint handles too. A clock-only change does not change an
  editor-text fingerprint: without that revision, an old full buffer could replace newer history.
  Plain visible-text edits retain the current history, including clock changes since the client's read.
- **`block.move`**: the block and its children go under (last child), after or before a target on the same page.
  When the moved block's indentation changes, its descendants' indentation changes with it; their relative
  indentation, continuation text and properties are preserved. Markdown uses whitespace before bullets;
  Org headline stars follow the new depth. Blocks the move leaves in place keep their bytes, even when other
  blocks repeat their text: file lines are attributed to blocks by block identity, not text. Where Tine
  cannot tell which earlier block a block is (after a save in the same session reordered same-shaped
  subtrees), that block may keep its previous Markdown indentation instead.
  A move to another page is refused `cross-page` in this version.
- **`--run RUN`** (optional, every write; or `TINE_RUN`): commit the write to the graph's git repository as
  part of a run (see *Runs*). Checked before the write: a graph with no usable repository is refused `git` and
  nothing changes. **`--author NAME`** (or `TINE_AUTHOR`, default `agent`) names the agent on created blocks'
  `tine.author::` and on the run's commits; on `block.edit`, see above.
  **`--no-author`** skips automatic block attribution for personal scripts, including every
  block in an added outline. It overrides `TINE_AUTHOR` for block attribution, keeps existing
  and explicitly supplied properties as an app edit does, and leaves run commit identity unchanged.
  It conflicts with `--author NAME` (usage error, exit 2). An explicitly empty `--author`
  remains refused (exit 6). MCP does not expose this flag.

Kind `written`. Write replies carry no page text.

| field | type | presence | disclosure | meaning |
|---|---|---|---|---|
| `schema` | string | always | no | `"tine.cli/1"` |
| `kind` | string | always | no | `"written"` |
| `page` | string | always | no | the page id written (graph-relative path) |
| `name` | string | always | no | the page's name |
| `rev` | string | always | no | the page's rev after the write, from the written bytes; pass it as `--rev` to chain |
| `blocks` | array of string | always | no | the handles (`PAGE/POS~FP`) of the blocks created or changed, in the new text, in outline order; at most 200 |
| `more` | integer | always | yes | blocks created or changed beyond the 200 listed; the text output says how many |
| `git` | object | optional | yes | present only for a write with `--run`: its commit, or why it has none |
| `git.committed` | boolean | optional | yes | `true`: the write's bytes are committed. `false`: the file is saved but not committed (`git.error`, `git.message` say why: `refused:git` for a repository error, `refused:git-busy` when the branch kept moving) |
| `git.commit` | string | optional | no | the agent commit's id |
| `git.snapshot` | string | nullable | yes | the commit of the user's uncommitted edits to the file, made first under the user's git identity; `null` when `HEAD` already had the bytes the write started from |
| `git.index` | string | optional | yes | the committed file's index entry: `synced` (now matches the commit; changed under git's `index.lock` protocol, so a concurrent `git add` is never overwritten), `staged-kept` (the user had other content staged for the file; left staged, nothing of it lost). The index is installed before the branch moves; an index that cannot be written refuses the commit (`git.committed: false`, the file saved), never a moved branch over a stale index |

Read by the text output: `name`, `rev`, `blocks`, `more`, `git`.

Text: `written NAME rev REV`, then one handle per line, then `... and N more blocks` when `more` is non-zero,
then for a run write `committed COMMIT` (with `(your edits first: COMMIT)` when a snapshot was made) or
`warning: saved but not committed (ERROR): MESSAGE`, and a note when `git.index` is `staged-kept` or a warning
when it is `busy`.

### `block.delete`

`tine delete BLOCK [--yes|--force] [--rev REV]`. The block and its children, through the same write path.
If deletion would break incoming block references, it refuses before admission unless `--yes`
(alias `--force`, matching page deletion) is supplied. The refusal is `refused` (exit 6), with
`detail.reason: "confirmation"`, `detail.admitted: false`, and `detail.broken_refs` giving the
count; its message names the count and both confirmation flags. References wholly inside the
removed subtree do not require confirmation. No deletion is saved on refusal.

Kind `deleted`: the
`written` fields above (`blocks` is empty: the deleted blocks have no handle in the new text), plus:

| field | type | presence | disclosure | meaning |
|---|---|---|---|---|
| `schema` | string | always | no | `"tine.cli/1"` |
| `kind` | string | always | no | `"deleted"` |
| `page` | string | always | no | as `written` |
| `name` | string | always | no | as `written` |
| `rev` | string | always | no | as `written` |
| `blocks` | array of string | always | no | as `written` |
| `more` | integer | always | yes | as `written` |
| `deleted` | string | always | no | the deleted block's handle, as it was before the deletion |
| `broken_refs` | integer | always | yes | `((uuid))` references elsewhere in the graph to an `id::` in the deleted subtree, not counting references inside the subtree itself (the app's delete notice counts the same way) |
| `removed_text` | string | always | yes | removed block and children as a standalone page fragment, including properties, in the page's format; canonical indentation and LF line endings; the longest UTF-8 prefix fitting 65,536 bytes |
| `removed_text_omitted_bytes` | integer | always | yes | bytes omitted from that fragment after the prefix, zero when complete |
| `format` | string | always | no | `"md"` or `"org"`, the removed fragment's format, as in a page read |

Read by the text output: `deleted`, `broken_refs`, `name`, `rev`, `removed_text`, `removed_text_omitted_bytes`.

A run write's `git` object is as for `written`.

Text: `deleted HANDLE (breaks N references)`, then `NAME rev REV`, then the `git` line as for `written`,
then `removed text (block and children):` and the fragment. When incomplete, a final line says
`removed text truncated at 65536 UTF-8 bytes; omitted bytes: N`. Save this reply for recovery;
an incomplete fragment cannot restore the whole subtree. Confirmation never bypasses the
revision, read-only, ambiguity, round-trip, or guarded-save checks.

### Runs: `run.begin` / `run.show` / `run.end` / `run.revert`

`tine run begin|show|end|revert` (CLI slice 3, D-20261019-CL1…CL4; desktop only). A run is the commits whose
message carries the trailer `Tine-Run: RUN`; nothing about a run is stored anywhere else. The graph must be inside
a non-bare git work tree, on a branch, with no merge, rebase or cherry-pick in progress; otherwise every run verb
and every `--run` write is refused `git` before it changes anything. A `--run` write while another git command
holds the index (`index.lock`) is refused `git-busy` before it changes anything. A message carries a trailer only
in its final trailer block, as `git interpret-trailers --parse` reads it; the id quoted in a message's prose does
not make a commit part of the run.

The owner makes one run write, `run end` or `run revert` at a time: a write's save and its commits are one step,
so commits follow the order of the saves.

Each `--run` write, after its guarded save succeeds, commits only the file it wrote, built from the exact bytes
(never from the working tree or the index), on top of the branch tip by compare-and-swap: first, if the file at
`HEAD` differs from the bytes the write started from, a snapshot of those bytes under the user's git identity
(trailer `Tine-Snapshot: RUN`); then the written bytes under `NAME <agent@tine.invalid>`. A graph file that git
ignores is not committed (`refused:git`). The file's index entry then follows the commit, unless the user had other
content staged for it (`git.index`).

Both raw-content writers (runs and autocommits) check the exact work-tree-relative path, including a nested
graph prefix, for `filter`, `ident` and `working-tree-encoding` attributes. An attribute set to a value or true
refuses a run write with `refused:git`, naming the path and attribute, before flushing or saving the page.
False and unspecified attributes allow exact bytes; Tine never executes external filters. The check repeats
before creating any snapshot or agent blob, so a conversion introduced after the save leaves the saved page
uncommitted without storing its raw content in Git.

Both writers revalidate the captured branch identity while holding `index.lock`, before moving a ref or
changing the index. A concurrent checkout refuses the commit explicitly; a run reply reports
`git.committed: false` and says the file was saved but its commit is missing. It never retries on the new
branch. A same-branch concurrent commit still uses compare-and-swap retries.

| Refusal | In-scope threat | Recovery |
| --- | --- | --- |
| `refused:quitting` | quit or crash between a run write's save and its commit, which `tine run revert` would then miss | retry once Tine has restarted; nothing was saved |
| `refused:git` naming a conversion attribute | repository content conversion, including git-crypt plaintext disclosure | use Git's own conversion workflow; no page, ref, index or raw object is changed by the refused run write |
| `git.committed: false` naming a changed branch | concurrent honest terminal checkout between repository open and index locking | inspect the saved page and active branch before starting another write; neither branch nor the new branch's index is changed by the refused commit |
| `git.committed: false`, "the index could not be written" | disk error or full disk while the index is installed, before the branch moves (s3.7 P1/P1b) | the file is saved and the branch is unmoved, so no stale index sits under a new `HEAD`; the index is the old one or already stages the write, and the next commit records it |

- **`run.begin`**: kind `run`; `run` (the id, `r<hex seconds>-<8 hex>`), `branch`. Text: the id.
- **`run.show RUN`**: kind `run-commits`; `run`, `commits` (newest first: `commit`, `agent` (boolean; `false` =
  the user's snapshot), `author`, `subject`). Text: one line per commit.
- **`run.end RUN [-m MESSAGE]`**: kind `run-end`; `run`, `squashed` (the new commit, or `null`), `commits` (the
  run's agent commits), `kept_because` (nullable, disclosure: why nothing was squashed). It squashes only when the
  run's commits are contiguous at the branch tip, more than one, none reachable from another ref (a
  remote-tracking branch, another branch, a tag), and the tip has not moved; the squash has the tip's tree and the
  commit before the run as parent. Known limit: only local refs are checked. A push by URL that leaves no ref
  behind (`git push /path branch` with no remote configured), a copy of the repository made by a file sync
  (Syncthing) or a tracking ref deleted since cannot be seen, and the squash then rewrites commits another copy
  has. Text: `squashed N commits into COMMIT` or `kept N commits as they are: WHY`.
- **`run.revert RUN [--author NAME]`**: kind `run-revert`; `run`, `revert_run` (the revert's own run id),
  `pages` (one per page the run's agent commits touched: `page`, `reverted` (boolean), `rev`, `git` (as for
  `written`; the commit carries `Tine-Run: REVERT_RUN` and `Tine-Run-Revert: RUN`), `kept` (disclosure: blocks
  the revert left as the user has them, each `text` and `reason`: `changed-since` = the user changed it after the
  agent, `no-base` = the merge could not place it, `unclear` = an old block not brought back because the agent
  removed or rewrote it beyond pairing and the user has since changed or removed what the agent wrote; `text` is
  then the old block's first line), or `error` + `message` when that page was not reverted). The agent commits
  are undone newest first by a Concord three-way merge per page and one guarded write per page. Every page is
  read and merged before any is written: a page that cannot be read or merged refuses the whole revert with
  `refused:merge` and nothing changed. The pages are then saved one by one, not as one transaction: a page whose
  save fails is listed with its error and the pages saved before it stay reverted. The revert is itself a run, so
  `run revert REVERT_RUN` undoes its committed pages in one command; it is not a step of the app's Undo. Text:
  `reverted PAGE` / `unchanged PAGE` / `not reverted PAGE (ERROR): MESSAGE`, each kept block as
  `  kept your text (REASON): FIRST LINE` (`  not brought back (unclear whether you removed it) (unclear): FIRST
  LINE`), then `undo this revert: COMMAND run revert REVERT_RUN`. `run revert` passes the same index-lock gate as a
  `--run` write.

Only commits within 10 minutes before the run's begin time and at most 20,000 first-parent commits back are
searched.

### `page.create`

`tine page create NAME` creates an empty page through the owner's guarded save,
with EditKind `create-page`. It creates no blocks, so there is no `tine.author::` to
add. An existing page, alias or file refuses as `refused:page-exists`; two spellings of a new page named at once
(`Foo`, `foo`) create one page and refuse the other this way. A name that is a date no page claims creates that
day's journal file, as for `add --page`. Its payload
and text are the `block.edit` / `written` fields above (`blocks: []`, `more: 0`).
An absent page cannot match `--rev` (`stale`). `--run` uses the existing commits.

### `page.rename`

`tine page rename OLD NEW` calls the app's rename operation, including references,
namespaces, titles, the home page and favorites. An alias typed as the source is renamed
itself: its declarations and references are respelled and the page declaring it keeps its
name and file. A reference-only source or fileless namespace parent uses the same operation:
references and physical descendants move without creating a placeholder page.
Renaming a page to an alias it declares itself is one step, and the declaration stays.
A destination another file holds, or an alias another page declares, refuses as
`refused:page-exists` (for an alias, the message names the page it opens); merging
requires confirmation in the app. The same refusal covers every other name the rename
touches (each name under the source, from a file, a reference or any page's alias, and
the aliases the source declares): one that would become a name another page already
holds (the message names both spellings and that page), or one several files claim (the
message names the files). Every other refusal of the app's rename planner (a name no
page or alias has, a journal day as the source, a name inside the source's own namespace, a
moved file with conflict markers that would need a rewrite) refuses as
`refused:rename-refused` with the planner's message. All of these come before any change
(`detail.admitted: false`). The rename's check of every file it would write (the
conceptual model's P2 and P3, R-RENAME-CHECK) also refuses as `refused:rename-refused`,
before any change, naming the file as it is on disk: either Tine's next save of that
file would rewrite its header, so the rename cannot write it as it is (the message says
to open the file in the Tine app, save it once, then repeat the rename; no `tine` verb
saves a page without changing it), or Tine's rewrite of it would not read back as the
rename intends, which is a bug in Tine (the message asks for a bug report). A date whose day has a journal file is owned by that
journal under every spelling the app accepts for the day (`2026_11_02`, `2026-11-02`,
`Nov 2nd, 2026`), so it refuses the same way and writes nothing. A date no file claims is
an ordinary page under `pages/` with exactly that name: `[[NAME]]` then opens it, and the
day's other spellings keep meaning the journal day (conceptual model D-20261107-KD). Duplicate source claimants return `ambiguous`.
The window saves typed text first and receives the app's rename report to refresh
navigation (by `report.renamed`) and rewritten pages. A graph-wide rename cannot use the existing
single-file revision guard or run commits: `--rev` or `--run` (including `TINE_RUN`)
refuses as `refused:rename-options` before any change. An error from the app's I/O
adapter whose admission cannot be proved returns `uncertain` with
`detail.admitted: null`; inspect disk and any rollback diagnostic before retrying.
The home page and `:favorites` (with `:tine/favorites-page`) follow in one
config.edn step, its own guarded transaction after the page operation. If page/referrer
publication succeeded but that config.edn write failed, it returns `uncertain` with
`detail.admitted: true` and `detail.report` containing the known applied page changes
(`home_page: null`, no `favorites`). The window receives that report too. This error
is a partial outcome, never a no-change refusal; inspect config.edn's home page and
favorites before retrying. A config.edn the step cannot read or edit safely is left
unchanged without failing the rename: `report.config_skipped` says why.

| field | type | presence | disclosure | meaning |
|---|---|---|---|---|
| `schema` | string | always | no | `"tine.cli/1"` |
| `kind` | string | always | no | `"page-renamed"` |
| `old` | string | always | no | canonical file title, or trimmed source name for a fileless source |
| `name` | string | always | no | requested destination title, trimmed |
| `report` | `tine_ops::pages::RenameReport` | always | no | app operation report |
| `report.outcome` | string | always | no | `renamed` for every admitted rename, also one that changes no page bytes (every referrer left unspellable, already reading the new name, or conflicted); its config.edn step runs either way. `unchanged` only when the request names the page's own spelling: nothing is written |
| `report.touched` | array | always | no | old paths and whether they moved |
| `report.renamed` | array | always | no | every page identity the rename moved: the renamed page (one with no file too), each file-backed namespace descendant, and each reference-only namespace member named by an applied rewrite (links, tags, macro/query arguments and Org file links, including namespace parents; `path` is `null`). Skipped conflicted files contribute no reference-only members. Once per page, in no promised order. The app's window moves its tabs (closed ones too), Recent and sidebar by exactly this list. Empty for `unchanged` |
| `report.renamed[].from` | string | always | no | the page's name before the rename |
| `report.renamed[].to` | string | always | no | the name the rename gave it (its file name or title, and the references that followed) |
| `report.renamed[].path` | string | nullable | no | graph-relative path of its file before the rename; `null` for a renamed page with no file and for a reference-only member |
| `report.skipped_conflicted_referrers` | array of string | always | yes | referrers carrying VCS markers left unchanged; text prints each path |
| `report.site_exceptions` | array | always | yes | every name site the rename left unchanged because it cannot spell the new name there, and every property key it wrote in key spelling (lower-cased, whitespace hyphenated) that differs from the new name; sorted by `path`, then `start`; empty when there are none; text prints one line per site |
| `report.site_exceptions[].path` | string | always | no | graph-relative path of the file before the rename |
| `report.site_exceptions[].start` | integer | always | no | byte offset where the site starts in that file before the rename |
| `report.site_exceptions[].end` | integer | always | no | byte offset where the site ends (exclusive) |
| `report.site_exceptions[].kind` | string | always | no | `link`, `tag`, `embed`, `propertyKey`, `propertyValue`, `query` or `macroArg` |
| `report.site_exceptions[].disposition` | string | always | no | `unspellable` (left as it was) or `normalizedKey` (the key was rewritten in key spelling) |
| `report.home_page` | string | nullable | no | new home-page title when changed |
| `report.favorites` | object | optional | no | config.edn's favorites after the rename, present only when they changed: `names` (`:favorites`, in order) and `page` (`:tine/favorites-page`, nullable). A merged-away page's favorite moves to the survivor; after a merge the list keeps the first entry of each page or day it opens (an alias spelling and its page are one); an alias spelling is never rewritten |
| `report.config_skipped` | string | optional | yes | why the config step left config.edn unchanged (unreadable, or a value it cannot edit safely); home and favorites may still name the old page; text prints the reason |

### `page.delete`

`tine page delete NAME --yes` (alias `--force`) uses the host's delete operation,
including graph trash and its checked-byte guard. Without confirmation it refuses
as `refused:confirmation`. It asks the app's delete which file a name takes, as a
page, else (when nothing answers the name as a page) as a journal day. A missing page,
or a name only an alias declares, is `not-found`; duplicate identities are `ambiguous`,
a stale `--rev` is `stale`, and read-only pages refuse. A pending
admitted deletion returns `unwritten`, `superseded` or `uncertain`, never success
before publication. `--run` commits the deletion.

| field | type | presence | disclosure | meaning |
|---|---|---|---|---|
| `schema` | string | always | no | `"tine.cli/1"` |
| `kind` | string | always | no | `"page-deleted"` |
| `page` | string | always | no | deleted graph-relative file path |
| `name` | string | always | no | canonical page title |
| `broken_refs` | integer | always | yes | indexed linked page referrers plus block references broken by removing the page; text always prints the count |
| `git` | object | optional | no | run commit result, with the same disclosures as `written.git` |

### `ref` / `embed`

`tine ref BLOCK` prints `((uuid))`; `tine embed BLOCK` prints
`{{embed ((uuid))}}`. They ensure a durable lazy block id with the same property
editor as Copy block ref, through `save-block`. They insert no blocks and preserve
attribution. Handles, `--rev`, `--run` and failures follow block writes. Duplicate
ids within one page refuse as `stale` with candidate handles; ids claimed by
multiple pages refuse as `ambiguous`. The text is the reusable syntax alone, plus any run
commit disclosure; success means the id is written to disk.

| field | type | presence | disclosure | meaning |
|---|---|---|---|---|
| `schema` | string | always | no | `"tine.cli/1"` |
| `kind` | string | always | no | `"ref"` or `"embed"` |
| `page` | string | always | no | target's graph-relative file path |
| `name` | string | always | no | target's page title |
| `rev` | string | always | no | written page revision |
| `blocks` | array of string | always | no | target's full handle |
| `more` | integer | always | no | `0` (one target) |
| `uuid` | string | always | no | persisted block id |
| `text` | string | always | no | reusable reference or embed syntax |
| `git` | object | optional | no | run commit result, with the same disclosures as `written.git` |

## The text outline

One block per line, indented two spaces per level:

```
# a
id pages/a.md rev d24f22bfce0d5568
1~diekug [tine.author:: claude] one
         id:: 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f
  1.1~3as2k7 under one
2~hl6h22 TODO two
```

- The address of a page read is the block's **handle**, `POS~FP`: its outline position (`1`, `1.2`,
  PROTOCOL §10) and a 6-character fingerprint of its editor text (lowercase base32 of FNV-1a 64 over
  the shared built-in editor projection; OG hidden built-ins, including SRS keys,
  are left out, as are `tine.quote::`, `tine.quote-prefix::`, `tine.quote-suffix::` and `tine.author::` only when the block's own
  primary properties include `tine.quote`). Ordinary author/context properties contribute to the fingerprint.
  Graph-configured hiding does not alter fingerprints; handles remain independent of that display preference.
  A write names a block as `PAGE/POS~FP` or by its `id::` UUID; the fingerprint
  resolves only when exactly one block on the page has it, else `stale`. The `--json` page carries the
  same string as each block's `handle`. Continuation lines align under the first line's text.
  A block preview (`block show`) prints the same handles: page-absolute positions (a block at `3.1`
  prints `3.1~FP`, its children `3.1.1~FP`). The preview's text, positions and fingerprints all come
  from one read of the page as the host holds it, so a handle it prints names the block it shows or
  is `stale`. The group's `page` is the name the graph's index resolved to the file it read, never
  a name the bytes declare since (a new `title::`), so the address a handle forms opens that same
  file. When the page cannot be read at that moment the preview comes from the graph's index
  and prints positions relative to the block, with no handles. Result groups (`refs`, `query`) print positions only.
- **Attribution sits beside the address** (spec A3: "each block line starts with its address and
  its `tine.author::` when there is one"): `ADDRESS [tine.author:: NAME] first line`. The `tine.author::` property
  line is not repeated among the block's other lines. The JSON `raw` is unchanged and still holds
  it. Other properties are shown as lines under the block, as written.
  The key is `tine.author` (D-20261102-PNS, Discussion #825; earlier versions used a bare `author::`, with no
  reader kept for it). A user's own `author::` (book notes) is an ordinary property line.
- **Whether a block has an author is the projection's answer.** The text reads `properties`
  (`BlockDto.properties`, the DocBlock projection in `tine-index`, which treats a `key::` line inside a
  code fence as content) and does not scan `raw`. A literal `tine.author:: NAME` line in a code fence is
  content: it is neither attribution nor hidden. A block with no `properties` entry for `tine.author` has
  no attribution.
- Continuation and property lines are indented under the address.
- A block preview cut by its bound ends with a line naming how many nodes were omitted
  (`block.truncated`).

## Errors

`COMMAND` in a hint is the program's name as it was started: the file name it was run under when that is one plain
word (`tine`, `tine-beta` for the Beta's Linux packages, `tine.exe` on Windows), otherwise `tine`. Usage lines and
`--help` print the same name (`crates/tine-owner/src/command_name.rs`). A hint answered by the graph's owner prints the
owner's name. The version line names the product, `tine`, under every name.

A failed command prints one line to stderr and exits non-zero.

- Text: `tine: <code>: <message>`. A refusal puts its reason in the code so a script can match
  it: `tine: refused:<reason>: <message>` (spec A3). Ambiguity candidates and a query's
  diagnostics follow as indented lines (`  candidates: …`, `  diagnostic: …`).
- `--json`: one line, the envelope below, on stderr.

```json
{"schema":"tine.cli/1","error":{"code":"…","message":"…","detail":{"admitted":false}}}
```

| field | type | presence | meaning |
|---|---|---|---|
| `schema` | string | always | `"tine.cli/1"` |
| `error.code` | string | always | one of the codes below |
| `error.message` | string | always | prose for a person; not stable |
| `error.detail` | object | optional | owner replies always carry `detail.admitted`; a client-side failure (no reply) has no `detail` |
| `error.detail.admitted` | boolean or null | optional | whether the owner admitted the request (PROTOCOL §2.4); present on every owner reply; `null` for `uncertain` (unknown) |
| `error.detail.candidates` | array of string | optional | `ambiguous`: the page ids the name could mean, or for a duplicated `id::` the names of (at most two of) the pages holding it; `stale`: the handles (`POS~FP`) of the blocks a handle could mean |
| `error.detail.page` | string or null | optional | a write's page id (`stale`, `refused` and the admitted write codes) |
| `error.detail.handle` | string | optional | `stale`: the handle that no longer resolves |
| `error.detail.rev` | string | optional | `stale` on `--rev`: the page's current rev |
| `error.detail.uuid` | string | optional | `refused` / `broken-ref`: the UUID no block has |
| `error.detail.reason` | string | optional | `refused`: why (below); the text puts it in `refused:<reason>` |
| `error.detail.broken_refs` | integer | optional | `block.delete` confirmation refusal: count of incoming references the deletion would break |
| `error.detail.diagnostics` | array of `Diagnostic` | optional | `bad-args` from a query that does not parse |
| `error.detail.diag` | string | optional | `internal`: the diagnostic id (below) |

### Error codes and exit codes

One mapping serves a reply from an owner and a failure to reach or become one
(`terminal.rs::EXIT_CODES`; this table is pinned to it). `0` is success. An unlisted code (an
owner newer than this `tine`) exits `1`, like `internal`.

| code | exit | meaning |
|---|---|---|
| `not-found` | 3 | the page, block or journal day does not exist |
| `ambiguous` | 3 | a name matched several pages (a read: an alias of several pages; a write: also a name several files claim), or a write's `id::` UUID is on several pages (nothing is written) |
| `busy` | 4 | the owner is yielding or stopping, or `page.current`'s frontend did not answer; not admitted. Reads retry for 30 s first |
| `unknown-verb` | 2 | the owner does not know the verb (an older Tine) |
| `bad-args` | 2 | arguments invalid for the verb; also a query that does not parse |
| `frame-too-large` | 2 | the request line was over the cap |
| `malformed` | 2 | the request was not a request object |
| `too-large` | 2 | a read answer would exceed a result or page bound |
| `protocol` | 5 | the owner speaks another protocol version |
| `owner-mismatch` | 5 | the endpoint belongs to another graph (hash collision) |
| `owner-start` | 5 | `tine serve` did not come up, or the owner's endpoint does not answer, or the owner stopped answering a read |
| `owner-unsafe` | 5 | the owner namespace or endpoint path is unsafe: on a shared Windows machine another account pre-created or loosened the directory, or occupied the pipe name (a lingering predecessor name is retried for 3 s first) |
| `owner-lock` | 5 | the owner lock call itself failed (not contention) |
| `unsupported` | 5 | no CLI owner on this platform (iOS/Android and unshipped targets) |
| `stale` | 6 | a write's page or block changed: `--rev` no longer matches, a handle no longer resolves (or resolves to several blocks), or something other than another command changed the page twice while the write ran. Not admitted; read again |
| `refused` | 6 | the owner refused; `detail.reason` says why (below). Nothing changed |
| `draft-failed` | 7 | a write was admitted but its draft could not be saved (disk full, app-data error); nothing changed |
| `unwritten` | 8 | a write was admitted and applied in the owner, but the file is not written yet; Tine keeps trying |
| `superseded` | 8 | a write applied, then a later edit replaced it before it was saved |
| `uncertain` | 8 | admitted, outcome unknown (the connection was lost after the request was sent; `tine serve --stop`) |
| `internal` | 1 | an owner bug or unnamed failure; the message leads with a diagnostic id |

Linux, macOS and Windows support all graph commands against the app or `tine serve`,
including automatic serve startup, app handover and `serve --stop`. Windows uses
the account-wide lock under Known Folder LocalAppData/tine-owners (resolved through
`SHGetKnownFolderPath(FOLDERID_LocalAppData)`) and the local-only
pipe `\\.\pipe\tine-<user-sid>-<16-hex-graph-hash>`. The owners directory is
created with an explicit protected DACL. Existing directories may
have inherited or unprotected DACLs: both explicit and inherited ACEs are checked
on every use. The owner must be the current user, SYSTEM or Administrators; reparse
points, null DACLs, unknown ACE types, and grants of write, delete, delete-child,
WRITE_DAC or WRITE_OWNER to anyone outside those principals refuse. Safe inherited
directories keep their ACLs; no permissions are repaired. New lock files also
get an explicit private protected DACL; existing lock files keep theirs. An
inherit-only CREATOR OWNER ACE is also safe on directories. The pipe
grants access only to the current user, rejects remote clients, and its first
instance retries an occupied name for 3 s while holding the owner lock, allowing
a predecessor's handles to drain, then refuses it. A busy pipe is waited on up to
the caller's I/O deadline; it is never reported as no owner. Before sending a hello
the client checks the connected pipe's owner and protected DACL. Unsafe permissions or pipe creation
conflicts report `owner-unsafe` (exit 5). Same-account processes are trusted.
Framing, caps, deadlines, custody checks, the 60 s handover bound and the rule that
a timeout never permits takeover are shared with Unix. On desktop, a namespace or
lock failure keeps the graph editable without a lease, with a persistent,
non-dismissible warning naming single-writer protection and the command line,
the cause, recovery instructions, Retry now, and copyable diagnostics. An owned,
non-symlink Unix owners directory can be explicitly tightened to mode 0700;
the repair preserves existing lock inodes. Foreign directories, symlinks and
Windows DACLs are never repaired by this action. The app retries every 3 seconds
after an attempt finishes, through the same custody-checked handover (up to
60 seconds per attempt); a newly started `serve` must yield and release its
lock before the app claims it. A timeout or refusal leaves the warning and
unleased editing in place. Successful acquisition clears the warning.

Lock discovery does not apply the Unix socket pathname limit. Missing Unix state
parents are requested with mode 0700; existing parent permissions are preserved.
An overlong account home therefore still permits the app to hold its durable
account-wide lock. Endpoint binding then fails separately, retaining the lease;
CLI discovery reports `owner-unsafe` (exit 5) with the endpoint pathname limit
before attempting to start another host. There is no alternate temporary or
environment-dependent lock namespace. A bind failure after acquisition keeps
the lock and does not enter the unleased retry path. iOS/Android
have no CLI and rely on one process per sandboxed app.
Failed arbitration remains a limit: two hosts may overlap from the failed claim
until acquisition/handover succeeds, including its wait. Persistent failure or
handover refusal can make that interval indefinite. Revision guards and durable
publication remain, but do not replace cross-process owner serialization.
See `docs/storage-contract.md` (L9-01/L9-02).

The client bounds each reply frame at 60 s, including `serve --stop`; partial
bytes do not restart that deadline. A timeout leaves admitted work and the owner
lease with the owner. Reads may retry within their retry window; a write or stop
whose reply is lost reports `uncertain` (exit 8) and is never resent automatically.

**Refusal reasons** (`detail.reason`, and `refused:<reason>` in the text):

| reason | when |
|---|---|
| `app-owner` | `tine serve --stop` to a graph the app owns |
| `draft-namespace` | a yield whose opening app keeps its drafts elsewhere |
| `unsaved` | the page has typed text Tine could not save; save or discard it in the app |
| `page-busy` | other work held the page, or the write waited 45 seconds behind other commands writing to it; try again |
| `host` | the page host refused the write |
| `no-host` | no page host could be started for the write |
| `read-only` | the page or graph is read-only in Tine (unreadable `config.edn`, a bundled Guide page, or an Org page that cannot round-trip) |
| `owner-lock` | this window does not hold the graph's owner lock, so draft-backed deletions cannot run |
| `does-not-round-trip` | the new text would not read back as written (an unclosed fence, a line that becomes a new block) |
| `renames-page` | the write would give the page another name through its title; use `COMMAND page rename OLD NEW`, as the message spells it |
| `page-properties` | malformed agent input would turn an outline write into page properties, changing page metadata; use `COMMAND prop set --page PAGE KEY VALUE` on an existing page |
| `store` | the store refused the save plan |
| `cross-page` | `move` between two pages (not supported yet) |
| `broken-ref` | `add` content names a `((uuid))` no block has (`detail.uuid`) |
| `page-exists` | page creation or rename would replace an existing file or alias |
| `rename-refused` | `page rename` refused by the app's rename planner for another reason, or by the rename's check of a file it would write (message says why and names the file); nothing changed |
| `confirmation` | `page delete`, or `delete` of a block whose removal would break incoming references, needs `--yes` or `--force` |
| `rename-options` | graph-wide `page rename` cannot use the single-file `--rev` guard or run commits |
| `revision-required` | `block.edit` supplies a parser-owned LOGBOOK drawer without the read's `--rev`; reread and pass that revision |
| `git` | a run verb or `--run` write: the graph's git repository cannot take the run's commits (none, bare, a merge/rebase in progress, a detached HEAD, an ignored file, a libgit2 error) |
| `git-busy` | a `--run` write while another git command holds the index (before any change), or inside a `git` object: the branch kept moving while a run write committed |
| `quitting` | a `--run` write while Tine is exiting: nothing was saved; retry once it has restarted |
| `merge` | `run.revert`: a page's Concord merge refused it (nothing changed); inside a page entry, the same for a page that changed between the check and its write |
| `kernel` | the edit itself cannot apply to the block (message says why) |
| `kernel:<reason>` | the outline refused the verb: `kernel:depth_cap`, `kernel:cycle`, `kernel:read_only`, `kernel:frozen`, `kernel:cross_page_merge`, `kernel:header_root`, `kernel:no_outline_step`, `kernel:incomplete`, `kernel:unparseable` |

Spec A3's "1 refused or failed" is superseded for refusals by PROTOCOL §2.3 (`refused` is 6);
exit 1 is `internal`, an unlisted code, and a `tine serve` failure that has no code of its own.
A usage error before any request (no graph found) exits 2.

`tine serve GRAPH` has the same mapping: its typed startup failures `owner-lock`, `owner-unsafe`
and `unsupported` exit 5 (the text on stderr starts `tine serve: <code>: …`); any other failure
exits 1; a clean stop, or losing the lock race to another owner, exits 0.

### Diagnostic ids of `internal` errors

An `internal` error message starts with one of these ids (`<id>: <detail>`), `detail.diag` repeats
it, and the owner logs the id on its stderr (`[tine] <id>`) with the detail in the debug log only.
The set is closed (`tine_owner::verbs::Diag`) and this table is pinned to it.

| id | when |
|---|---|
| `cli-graph-load` | the graph's load failed, or the Store closed under a read |
| `cli-reply-encode` | a reply payload could not be encoded as JSON |
| `cli-read-failed` | a references, block preview or search read failed |
| `cli-query-failed` | a parsed query failed to run |
| `cli-store-failed` | the Store failed a page read in a way no code names |
| `cli-write-failed` | a write's plan failed on an I/O error, planned no bytes, or `page.current` could not obtain the graph link identity |
