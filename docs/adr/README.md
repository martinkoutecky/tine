# Architecture Decision Records

Short, append-only notes on the **load-bearing** decisions behind Tine — the ones
where knowing *why* matters later, so we (and contributors, and the AI that does
much of the implementation) don't silently undo a deliberate choice.

This is **not** a log of every decision. Record one when a choice is architectural
and would be expensive or risky to reverse — a framework, a data-flow boundary, a
format commitment, a safety invariant. Skip the rest.

## Format

One file per decision, `NNNN-short-title.md`, using
[Michael Nygard's template](https://cognitect.com/blog/2011/11/15/documenting-architecture-decisions)
(see [`template.md`](template.md)): **Context → Decision → Consequences**, plus a
**Status**. Keep it to a screen. Don't edit a decided record to change its meaning;
if a decision is reversed, add a *new* ADR that supersedes it and flip the old one's
status to `Superseded by NNNN`.

## When to write one

When a load-bearing decision is actually made (not when it's merely floated). If
you're the AI implementing such a change, write the ADR in the same chunk of work —
see the project `CLAUDE.md`.

## Index

Which module owns each question today (editing, acceptance, publication, page
identity, graph lifetime, disposal) is in [`../OWNERSHIP.md`](../OWNERSHIP.md);
where an ADR below names an older owner, that page wins.

| # | Decision | Status |
|---|----------|--------|
| [0001](0001-tauri-webkitgtk-over-electron.md) | Tauri + the OS webview (WebKitGTK) instead of Electron | Accepted |
| [0002](0002-solidjs-frontend-owns-the-edit-tree.md) | SolidJS, and the frontend owns the live edit tree | Accepted |
| [0003](0003-pure-rust-core-thin-ipc.md) | A pure-Rust core (`tine-core`) behind a thin IPC layer | Accepted |
| [0004](0004-operate-on-the-logseq-format-og-parity.md) | Operate on the Logseq on-disk format; match Logseq by default | Accepted |
| [0005](0005-lsdoc-separate-parser-crate.md) | `lsdoc`: a separate, public mldoc reimplementation | Accepted |
| [0006](0006-in-browser-wasm-parsing.md) | Parse in the browser via `lsdoc` compiled to WASM (vendored) | Accepted |
| [0007](0007-data-safety-invariants.md) | Data-safety invariants: never silently overwrite | Accepted |
| [0008](0008-lazy-block-body-rendering.md) | Lazy block-body rendering (render-once-keep), not windowing | Accepted |
| [0009](0009-one-block-facet-source-on-the-dto.md) | One source for block-header facets: the lsdoc parse, shipped on the DTO | Accepted |
| [0010](0010-lsdoc-canonical-html-skeleton.md) | lsdoc owns the canonical HTML skeleton; the export consumes it, the frontend conforms | Accepted |
| [0011](0011-in-app-self-update.md) | In-app self-update on Windows/Linux via the Tauri v2 updater (macOS manual) | Accepted |
| [0012](0012-save-watch-edit-coherency-protocol.md) | The save/watch/edit coherency protocol has one shape — don't add a second | Accepted |
| [0013](0013-block-identity-vs-rendered-instance.md) | One block, many rendered instances: focus/caret ownership rules | Accepted |
| [0014](0014-cache-gen-invalidation-contract.md) | Derived caches self-invalidate via `cache_gen` — no hand-rolled invalidation | Accepted |
| [0015](0015-lsdoc-wire-contract.md) | The lsdoc wire contract: what Tine may assume about lsdoc's output | Accepted |
| [0016](0016-mock-backend-intentionally-lossy.md) | The mock backend is an intentionally lossy dev double | Superseded by [0081](0081-browser-mock-on-the-core.md) |
| [0017](0017-snapshot-scope.md) | Launch snapshots cover text + config + PDF highlight sidecars, not asset bytes | Accepted |
| [0018](0018-in-app-lsdoc-mldoc-diff-panel.md) | In-app lsdoc↔mldoc diff panel bundles mldoc lazily and runs it in a worker | Retired |
| [0019](0019-raw-html-sanitizer.md) | Raw HTML renders live via a shared sanitizer allowlist (DOMPurify + ammonia), mirrored and contract-tested | Accepted |
| [0020](0020-sync-conflict-merge.md) | Sync-conflict copies: detect + block-tree merge from one shared alignment; resolve only through the safe save path | Accepted |
| [0021](0021-pdf-export.md) | PDF export reuses the HTML render + the webview's own print engine (hidden iframe + `window.print()`; on macOS the app opens the print sheet), no new deps | Accepted |
| [0022](0022-logbook-clock-drawer-format.md) | Logbook CLOCK drawer parsing and writes live in one Rust module shared with wasm | Accepted |
| [0023](0023-sheets-render-substrate.md) | Sheets lays out on CSS Grid max-content tracks (Phase-0 spike GO; table-auto rejected) | Accepted |
| [0024](0024-sheets-header-row.md) | Sheets positional-grid header row is explicit opt-in (`tine.header:: true`), never auto-detected | Accepted |
| [0025](0025-sheets-mode-boundaries.md) | Sheets mode boundaries: click selects, double-click edits, Esc ladder, flow-out not wrap | Accepted |
| [0026](0026-sheets-field-schema.md) | Sheets field schema: `tine.fields::` scalar grammar, per-tag + per-view homes, declared-first columns, typed cells | Accepted |
| [0027](0027-sheets-tags-writeback.md) | Tags write-back is span-guided and delta-shaped (first line only); tag boards use the Notion multi-group model | Accepted |
| [0028](0028-sheets-formula-dsl.md) | Sheets formulas: Bases-model typed expression DSL, `tine.formula.<name>::` lines, errors as values, derived never stored | Accepted |
| [0029](0029-sigkill-webkit-children-on-exit.md) | SIGKILL WebKitGTK's helper processes at quit (Linux) to prevent the GL-driver exit-teardown coredump (was master's 0023; renumbered in the sheets merge) | Accepted |
| [0030](0030-query-view-unification.md) | Query view unification: query DSL owns membership, `tine.view::` owns presentation | Accepted |
| [0031](0031-recursive-cell-form.md) | Recursive sheet cell form: compact and hosted grids with structural clipboard paste | Accepted |
| [0032](0032-pane-split-tree-architecture.md) | Split view: pane-router factory + focused-pane shims, pane split-tree, single journals feed pane | Accepted |
| [0033](0033-pane-select-nav-semantics.md) | Pane-select nav semantics: overlap-constrained stepping, pane-edge segments (split one pane vs the root), focus-follows-selection, 2-rung Esc ladder | Accepted |
| [0034](0034-one-nav-model-two-steppers.md) | One spatial nav model for sheets and panes: shared key protocol (navProtocol.ts), deliberately separate steppers (lattice vs tiling), dual-harness contract test pins the shared invariants | Accepted |
| [0035](0035-sheets-formula-builder-text-truth.md) | Sheets formula builder: expression text stays authoritative, AST edits deparse through a round-trip gate, unsupported shapes stay raw | Accepted |
| [0036](0036-in-app-guide.md) | In-app Guide pages are read-only bundled templates with explicit copy-into-graph writes | Accepted |
| [0037](0037-sheet-paste-mode-nest-vs-splat.md) | Sheet paste: edit mode nests a subgrid, select mode splats the region into the grid (amends 0031) | Accepted |
| [0038](0038-multi-window-multi-graph.md) | Multi-window, multi-graph (#70/#56/#55): one process, per-window graph map; #55 ships first single-graph; desktop-only | Accepted |
| [0039](0039-filesystem-scope-boundary.md) | Canonical graph root is a hard boundary for configured paths, windows, and backups | Accepted |
| [0040](0040-file-path-is-storage-identity.md) | Physical file path, not logical page name, is storage identity | Accepted |
| [0041](0041-rendered-outline-navigation-scope.md) | Outline navigation is scoped to the rendered model, not the whole page | Accepted |
| [0042](0042-one-query-plan-many-frontends.md) | One typed query plan serves friendly search, visual builders, DSL, and virtual query workspaces | Accepted |
| [0043](0043-canonical-reference-evidence.md) | Canonical reference occurrences and evidence (code-exclusion rule superseded by 0077) | Accepted, superseded in part by 0077 |
| [0044](0044-objective-launcher-ranking.md) | Objective search classes and bounded launcher frecency | Accepted |
| [0045](0045-tine-native-plugin-platform.md) | Tine-native plugins run as capability-limited WebAssembly guests | Accepted |
| [0046](0046-declarative-plugin-settings-and-themes.md) | Plugin settings and themes are separate declarative host contracts | Accepted |
| [0047](0047-android-plugin-platform-at-launch.md) | Android joins the initial plugin-platform launch through explicit opt-in | Accepted |
| [0052](0052-ios-plugin-platform-apple-4-7-2.md) | The plugin API may never re-export native surface (Apple 4.7.2); read before widening `PLUGIN_CAPABILITIES` | Accepted |
| [0056](0056-concord-base-ledger.md) | Concord base ledger: the last two agreed texts per page, in app data, feed 3-way sync-copy reviews; never an authority | Accepted |
| [0058](0058-privacy-safe-diagnostic-flight-recorder.md) | Diagnostics are a privacy-safe flight recorder, persisted in app data (bounded, atomic, no graph bytes) | Accepted |
| [0059](0059-bounded-theme-presentation-presets.md) | Theme API 0.2 adds bounded host-owned typography, journal-header, and Today-summary presets | Accepted |
| [0061](0061-crash-surviving-unsaved-drafts.md) | Unsaved drafts survive a crash in one app-data draft store (only while a page cannot be saved; bounded; 8e capsule is a record in it) | Accepted |
| [0062](0062-whole-graph-text-snapshots.md) | Launch snapshots cover graph text across the whole graph (schema 3, master's wire format; og-B port of ffb4cb3d7) | Proposed |
| [0068](0068-bounded-desktop-cli.md) | The desktop binary exposes a bounded, scriptable CLI: one clap schema owns parse, help, man pages and forwarded launches (og-D port of master 0068) | Proposed |
| [0070](0070-og-launch-checkpoint.md) | A dumb launch checkpoint in app data serves the last published generation at launch, then a full stat diff reconciles it before Ready (GH #623) | Accepted |
| [0071](0071-open-only-tine-links.md) | External tine:// links use lazy graph UUIDs and open existing graph, page or block targets | Accepted |
| [0072](0072-window-large-outlines.md) | Window large outline shells with measured re-entry geometry (GH #623) | Accepted |
| [0073](0073-share-inbox.md) | Share inbox for native capture (GH #608) | Accepted |
| [0074](0074-launch-backups-are-one-zip-per-snapshot.md) | Launch backups are one verified zip per snapshot (schema 5; an unchanged launch writes nothing; supersedes 0062 as the write format) | Proposed |
| [0075](0075-margin-dialogue-comments.md) | Margin dialogue: a comment is an ordinary child block with `quote::`; the anchor is re-derived, never stored | Proposed |
| [0076](0076-quick-share-device-records.md) | Quick share keeps its account and share keys in two private app-data files | Proposed |
| [0077](0077-unlinked-mentions-count-code-text.md) | Unlinked mentions count text inside code, math and other literal regions (supersedes 0043's code-exclusion rule; matches OG) | Accepted |
| [0080](0080-theme-typography-local-fonts.md) | Theme API 0.3 lets a package name local fonts and a block line height (closed grammar, no CSS, no downloads) | Accepted |
| [0081](0081-browser-mock-on-the-core.md) | The browser mock answers no graph question: the browser core does | Accepted |
| [0082](0082-durable-rename-pairing.md) | A rename's pairing is recorded in its operation draft | Superseded by 0083 |
| [0083](0083-a-start-decides-and-the-running-order-writes.md) | A start decides about a cut-off rename or merge, and the running order does the writing | Accepted |
| [0084](0084-text-that-waits-for-a-button.md) | Text that waits for a button is kept outside the graph | Accepted |
