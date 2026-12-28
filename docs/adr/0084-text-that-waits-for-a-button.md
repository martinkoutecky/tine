# 0084. Text that waits for a button is kept outside the graph

- **Status:** Accepted
- **Date:** 2026-12-26

## Context

A Quick Capture and custom CSS are in no file until the user presses a button.
Quick Capture held its text in its window, so Escape, a quit or a crash lost it.
Custom CSS had a draft in the device settings, and leaving its editor could save the
file unasked. A comment reply, a formula and a query edited as text wait for a button
too. They are not kept yet: which block such a text belongs to after a restart is a
question of its own.

The page host's crash drafts do not fit: they hold what a page would be, and a
start puts them back into it. Text that was never sent must not reach a page.

## Decision

Each such text is one file in Tine's app folder,
`kept-text/<graph key id>/<name>.json`, or `kept-text/device/` when it belongs to
no graph: `{"version":1,"rev","place","text","at"}`. A file is written through a
private temporary file, fsync and rename.

- **The file's name is the text's only name.** A copy under another name (a
  backup, a sync conflict) is a text of its own.
- **`rev` names one state of the text.** The window makes a new one for every
  change of `text` or `place`, since a capture's title is typed too. A write
  or a removal names the states its window has seen; Rust alone compares them with the file, under one lock. A file that holds another
  state is left, and the new text gets its own file.
- **`place`** says in the window's terms what the text belongs to; Rust stores it
  and does not read it: `{"kind":"capture","title"}`, or
  `{"kind":"css","global","saved","revision"}` with the text and the revision of the
  file it was typed on.
- **Another version.** A file whose `text` can be read is listed with it, whatever
  its `version` and `place`. One this Tine does not know stands in no box and is
  never written again; it can be copied and thrown away. A newer format keeps
  `text` readable. A change to the meaning of a field, or a new kind of place
  with fields of its own, gets a new `version`.

`src/keptText.ts` is the only owner in a window. A box has one text, from when it is
opened until it is left, and never looks for another meanwhile. A text ends in two
ways: it is thrown away, or it was saved: the CSS file was written, or the graph
window confirmed that the page with the capture was.

An older Tine's custom CSS draft in the settings is moved into a file. It leaves the
settings only when the store holds it: left again while the first one, edited since,
waits, it stays there and is moved when that one has ended.

## Consequences

- A new text box that waits for a button gets this with one call (`keptBox`), and
  a test fails for a box that does not say what becomes of its text.
- An older Tine does not see these files. Texts kept by the newer one wait.
- Text can be offered twice when Tine dies between sending and saving. That is
  chosen over losing it.
- An old copy of the app folder restored over the present one offers texts again
  that were filed or saved since. So does a file that could not be removed then,
  after the next start.
- After a power loss in the very second a graph's first text is kept, its new
  folder may be missing.
