# 0084. Text that waits for a button is kept outside the graph

- **Status:** Accepted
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
`kept-text/<graph key id>/<name>.json`, or `kept-text/device/` when it belongs to
no graph: `{"version":1,"rev","place","text","at"}`. A file is written through a
private temporary file, fsync and rename.

- **The file's name is the text's only name.** A copy under another name (a
  backup, a sync conflict) is a text of its own.
- **`rev` names one state of the text.** The window makes a new one for every
  change of `text` or `place`, since a capture's title and a new formula's name
  are typed too. A write or a removal names the states its window has seen; Rust
  alone compares them with the file, under one lock. A file that holds another
  state is left, and the new text gets its own file.
- **`place`** says in the window's terms what the text belongs to; Rust stores it
  and does not read it. In the graph it is `{"on":"page","page","kind"}`,
  `{"on":"block","page","kind","id"}` or `{"on":"block","page","kind","raw"}`. A block
  that has an `id::` is found by that id, on any page, by the lookup of block
  references. One without is found by its text `raw`, on its page only. One that
  another block on its page equals gets an `id` that no block has: its text is in the
  list only. The place is written together with the text, never by itself: following
  a block writes nothing, and the next key writes where the block is by then. The
  `saved` of a query, and of a formula that
  exists already (optional there), is what it was typed on, as it is written in its
  block or dialog.
- **Another version.** A file whose `text` can be read is listed with it, whatever
  its `version` and `place`. One this Tine does not know stands in no box and is
  never written again; it can be copied and thrown away. A newer format keeps
  `text` readable. A change to the meaning of a field, or a new kind of place
  with fields of its own, gets a new `version`.

`src/keptText.ts` is the only owner in a window. A box has one text, from when it is
opened until it is left, and never looks for another meanwhile. When the block under
an open box becomes another one, the box counts as left: a block is the same one while
Tine edits it, moves it, or brings it back with Undo, and a key that a load gives out
again is another block.

A text ends in two ways: it is thrown away, or it was sent and the page host says that a
version Tine itself wrote holds it, in the block it was put into. That proof stays when
the page is loaded anew. When it cannot come any more (Undo before the save, the file's
version taken, the page given up) the text waits again at once. A dialog has no page: its
text ends when the dialog's query was really set.

When Tine itself writes a query anew (its title, a sort, a sample, a condition removed,
the other dialect), what is typed as text for it is typed on the new one, and its file
is written with that. Any other change, also Undo, is told over the box, and the text is not saved over it.

An older Tine's custom CSS draft in the settings is moved into a file once.

## Consequences

- A new text box that waits for a button gets this with one call (`keptBox`), and
  a test fails for a box that does not say what becomes of its text.
- An older Tine does not see these files. Texts kept by the newer one wait.
- Text can be offered twice when Tine dies between sending and saving. That is
  chosen over losing it.
- An old copy of the app folder restored over the present one offers texts again
  that were sent since. So does a file that could not be removed after sending,
  after the next start.
- A block without `id::` is found again by its text. When that is not certain, or the
  block was changed or moved after the last key and Tine started again since, the
  text is only in the list.
- After a power loss in the very second a graph's first text is kept, its new
  folder may be missing.
