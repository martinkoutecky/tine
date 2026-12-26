# 0084. Text that waits for a button is kept outside the graph

- **Status:** Proposed
- **Date:** 2026-12-26

## Context

A reply, a Quick Capture, custom CSS, a formula and a query edited as text are
not in a page until the user presses a button. Each box held its own text, so a
closed box, a graph switch, a quit or a crash lost it. Custom CSS alone had a
draft, in the device settings.

The page host's crash drafts do not fit: they hold what a page would be, and a
start puts them back into it. Text that was never sent must not reach a page.

## Decision

Each such text is one file in Tine's app folder,
`kept-text/<graph key id>/<id>.json`, or `kept-text/device/` when it belongs to
no graph: `{"version":1,"id","place","text","at"}`. `place` says in the
window's terms what the text belongs to; Rust stores it and does not read it.
A file is written through a private temporary file, fsync and rename. A write or
a removal names the text it replaces: a file that holds another one is left, and
the new text gets its own file.

`src/keptText.ts` is the only owner in a window. A text ends by being sent, its
file going only when what it was sent to is saved, or by being thrown away.

An older Tine's custom CSS draft in the settings is moved into a file once.

## Consequences

- A new text box that waits for a button gets this with one call (`keptBox`), and
  a test fails for a box that does not say what becomes of its text.
- An older Tine does not see these files. Texts kept by the newer one wait.
- Text can be offered twice when Tine dies between sending and saving. That is
  chosen over losing it.
- A block without `id::` is found again by its text. When that is not certain the
  text is only in the list.
- After a power loss in the very second a graph's first text is kept, its new
  folder may be missing.
