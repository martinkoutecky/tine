# 0021. PDF export: reuse the HTML render + the webview's own print engine

- **Status:** Accepted
- **Date:** 2026-07-05

## Context

Martin wants to export a page to PDF — a feature he used in Logseq (OG) via a
community plugin. OG itself ships **no** native PDF export (its `export.cljs`
offers only HTML / Markdown / OPML / PNG); the plugins that provided it did one of
two things: render the page HTML and call `window.print()` with a print
stylesheet, or rasterize the DOM with `html2canvas` → `jsPDF`.

Forces at play:

- **No new dependencies.** Tine deliberately keeps its weight down (it dropped the
  colour-emoji font to save 8 MB). A JS PDF writer (`jsPDF` + `html2canvas`, image-only,
  hundreds of KB) or a sidecar HTML→PDF engine (weasyprint / wkhtmltopdf /
  headless-chrome — external binaries to ship and sandbox) both fail this bar.
- **We already render the graph to HTML.** `publish.rs` renders any page to styled,
  self-contained HTML from the *same* lsdoc parser the app uses. That render is the
  expensive part, and it is done.
- **The editor virtualizes blocks.** Only the on-screen blocks of a long page are in
  the live DOM (ADR 0008, block virtualization), so `window.print()` on the *live app*
  would silently drop most of a long page. The export render is complete.
- **The webview can already print.** WebKitGTK / WebView2 / WKWebView each carry a
  browser-grade layout + pagination engine reachable through `window.print()` — real
  text, selectable, vector, paginated. `window.print()` is a native capability (unlike
  `window.confirm/alert`, which are wry no-ops — see the webkitgtk-confirm note), so it
  is available without a plugin.

The genuine alternatives were: (a) the JS raster route (rejected — bloat + poor
fidelity); (b) a sidecar engine (rejected — packaging weight, and it's the opposite
of the weak-machine target we optimize for); (c) a silent Rust
`webkit2gtk::PrintOperation` to a file (nicer UX, but Linux-only without
per-platform work, plus hidden-window load-timing complexity); (d) the print-dialog
MVP that reuses (b)'s render and the webview's engine.

## Decision

We will export a page to PDF by **rendering it to a self-contained HTML document in
`tine-core` and printing that document through the webview's own print engine**, via
the OS print dialog ("Save as PDF").

**macOS.** WKWebView ignores `window.print()`, so the hidden frame cannot open the
dialog there (discussion #1105). One function, `printFrame` in `src/pdf/print.ts`,
answers who prints. Linux and Windows print the frame. The macOS app writes the
frame's document, with the app's stylesheets and fonts inside it, and hands it to
`src-tauri/src/print_document.rs`, which loads it into a WKWebView of its own and
opens the system print sheet with the dialog's margin, given both by the document's
`@page` rule and by the print settings (a WebKit that reads the rule takes it over
the settings; an older one reads only the settings). That view has JavaScript off, no script message handlers, no
URL schemes and no base URL: the printed document cannot call Tine.

Concretely:

- `publish::page_print_html(graph, name)` renders one page to a **standalone** HTML
  document: the same block render as the site export, but with the stylesheet + a
  print stylesheet **inlined**, **no sidebar / search / app scripts**, and **image
  assets inlined as `data:` URIs** (a new `Ctx.inline_assets` flag; a dependency-free
  base64 encoder). It reuses the existing render path — it is not a second renderer.
- The frontend fetches that HTML and prints it in a **hidden same-origin `<iframe>`**
  (`iframe.srcdoc` → `contentWindow.print()`), so it prints the complete export
  document, not the virtualized live page and not the app chrome. Entry points: a
  page-title context-menu item **Export to PDF…** and an **Export current page to
  PDF…** command, both opening a small **pre-export dialog** (`PdfExportDialog`).
- The dialog exposes the options that map cleanly to a render/CSS knob (`PrintOpts`):
  **collapsed blocks — expand / keep folded** (a `render_block` recursion gate on
  `collapsed::`), **font size**, and **margins** (`@page`). Page size / orientation
  and header/footer are left to the OS print dialog, which already offers them.
- The document is **pinned to a light palette** regardless of the OS/webview theme (a
  PDF should never be white-on-black) and **disables Inter's `->`/`--` ligatures**
  (WebKitGTK renders them as garbled arrow/dash glyphs — the editor disables them for
  the same reason).
- The print doc **embeds the Inter faces it uses** (normal/italic/bold, latin subset,
  as `@font-face` data URIs) and sets `font-synthesis: none`. A print document is a
  *separate* document from the app, so it does not inherit the app's `@font-face`
  rules; without embedding, WebKitGTK falls back to a system font and — if that font
  lacks an italic face — *synthesizes* one, which its Cairo PDF backend renders
  garbled (screen looks fine, the PDF doesn't). Embedding real faces fixes that and
  keeps the PDF Inter-faithful and self-contained (~120 KB/export; non-latin still
  falls back).

## Consequences

- **Easier:** zero new runtime dependencies; the PDF's content is exactly the HTML
  export's (one render path to maintain, already tested); Linux and Windows work
  through the same `window.print()` path and macOS needs only its own way to open the
  dialog; the weakest webview (WebKitGTK) is a first-class
  target, not an afterthought.
- **Harder / costs we accept:**
  - The MVP is **dialog-driven** — the user picks "Save as PDF" (or a printer). A
    silent, no-dialog, choose-your-filename export (a Rust `export_pdf` command +
    `PrintOperation` file output) is a deferred follow-up (Linux-easy; Windows
    `PrintToPdfAsync` / mac `createPDF`, which does not paginate, are the per-platform cost).
  - **Whole-page only** for now; block-subtree export is a deferred follow-up.
  - Math and code are typeset in the window, with the bundled KaTeX and
    highlight.js, before the document is printed.
  - The print *document* render is screenshot-verified (`scripts/shot-printdoc.mjs`),
    but the interactive GTK print dialog can't be asserted headlessly — the
    end-to-end "dialog → good PDF" smoke test on real WebKitGTK is a tracked
    follow-up (see the backlog). On macOS `scripts/hosted-macos-print.mjs` saves a
    PDF from the real print sheet (CI scope `macos-print`).
