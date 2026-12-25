# 0083. A start settles a rename or merge that a crash cut off, once

- **Status:** Accepted (supersedes [0082](0082-durable-rename-pairing.md))
- **Date:** 2026-12-25

## Context

A page rename or merge writes several files: the new pages, the pages that link
to them, and the removal of the old pages. ADR 0082 made its order survive a
crash. A start took the half-done operation up again, and it stayed open beside
the user's work, over any number of starts, until every pair of it was settled.
That needed four phases per pair, decision files, private rewrites of the
record, proofs that a file had reached the disk and a guarded way back. Each
review found further states of it in which a text was on no page or a link named
a page that was never made.

## Decision

Nothing of a cut-off rename or merge lives on after a start.

1. While Tine runs the order is as before: new pages, links, old pages to the
   trash. Just before an old page goes, Tine looks whether the new page's file
   holds its text; if not, the old page stays. Giving up a new page that was not
   written yet gives up the whole operation.
2. At a start the recovery folder is synced. Then each cut-off operation is
   settled once, oldest first, before anything else touches a page.
3. For every new page: does its file hold its text, or is its place as the
   operation found it? If so for all, each is written with the ordinary guarded
   save, the unchanged link pages become ordinary unsaved text, and each
   unchanged old page goes to the trash beside its new one. What was changed
   meanwhile stays as it is.
4. Otherwise the operation stops. The old pages and their links stand. A new
   page's text is dropped only when the old page's file holds the same text; in
   every other case, a read error included, it is that page's unsaved text.
5. The operation's record goes. A crash in between repeats the same steps with
   the same result.
6. A page that Tine makes by itself without an old page (a Git pull, a new page
   or journal, the Guide, a highlights page) is asked the same question, page by
   page, since no old page depends on it. Is its place still as the operation
   found it, it is saved; else its text is that page's unsaved text. What the
   user typed on it since goes with it.
7. Any other recovered text whose page has no file is the user's and waits. A
   start cannot tell a page that was never saved from one deleted on another
   device. A text that waits after one start waits after every later one.

Every operation's record stands whole until none of its pages owes a save. The
format of the record does not change, and records of several pages without a moved
one, which earlier versions left, are read by the same rule. Decision files of earlier versions are
read, and stop their operation. None is written.

Unit cost: unchanged on the way of a rename without a crash, less one read of
the new page per removed page. A start reads each page of a cut-off operation
at most four times, and writes each new page and each removal as a save does. It
writes one plain record of what is still to be saved.

## Consequences

- The phases, the decisions, the rewrites, the durability witnesses and the
  guarded restoration of ADR 0082 are gone, over 1,300 lines.
- A rename whose new name was taken while Tine was not running is undone and
  not finished later. The user renames again.
- A new page of an operation that is deleted on another device between the crash
  and the start comes back once. The full list of what is taken for granted is in
  the storage contract, "Rename order".
- The Quint models have the rule (`settleOp`), with starts cut, failed or raced
  at each of their steps. The Lean proof is about the earlier rule.
