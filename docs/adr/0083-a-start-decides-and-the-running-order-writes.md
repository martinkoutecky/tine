# 0083. A start decides about a cut-off rename or merge, and the running order does the writing

- **Status:** Accepted (supersedes [0082](0082-durable-rename-pairing.md))
- **Date:** 2026-12-26

## Context

A page rename or merge writes several files: the new pages, the pages that link
to them, and the removal of the old pages. ADR 0082 made its order survive a
crash with a second way to run it after a start: four phases per pair, decision
files, private rewrites of the record, proofs that a file had reached the disk
and a guarded way back. Each review found further states of it in which a text
was on no page or a link named a page that was never made.

A first replacement let the start itself finish or undo the operation at once.
That was a second writer beside the ordinary one: a write that failed at that
moment was not tried again, and a second rename could start between.

## Decision

A start writes no page. It asks one question of each cut-off operation and puts
the answer into the state the running host already knows how to go on from.

1. While Tine runs the order is as before: new pages, links, old pages to the
   trash. Just before Tine removes or replaces an old page's file, it looks
   whether the new page's file holds its text; if not, the old file stays.
   Giving up a new page that was not written yet gives up the whole operation;
   the text of another new page goes with it only while the old page
   still has its text: its file is there and holds the text recorded for the old
   page itself, and nothing newer waits there. That is a question about the old
   page alone, since the operation may change the text it moves. A start that
   stops an operation asks the same (point 5). Only the running order says
   whether the operation still runs: given up or done, its record goes, and text
   typed on its pages afterwards has a record of its own.
2. At a start the recovery folder is synced. Then, oldest first and before
   anything can touch a page: is every new page's place as the operation found
   it, or does its file hold its text? A place that cannot be read counts as
   "as it was"; the guarded save finds out.
3. Yes: the operation runs again, as if it had just been made, with the same
   record, versions, order, guarded saves, new tries after a failed write, and
   the same "busy" for another operation on its pages. What was finished is not
   done again, except that a new page is saved once more.
4. A start decides nothing about what was changed meanwhile: the running order
   meets it, as without a crash. Text typed on a new page or a link page goes
   with the operation. A link page or an old page that another program changed is
   in conflict, the user decides, and the old page's file stays until then. An
   old page that was typed on stays beside the new one; if the new page's file no
   longer holds its text by then, the text typed under the old name is in
   conflict with the old page's file.
5. No, a place was taken: the operation stops. The old pages and their links
   stand. A new page's text is dropped only while the old page still has its
   text (point 1); else it is that page's unsaved text. The record goes.
6. A page that Tine makes by itself without an old page (a Git pull, a new page
   or journal, the Guide, a highlights page) is asked the same question for
   itself.
7. Any other recovered text whose page has no file is the user's and waits in
   "Unsaved changes", named: the first text of a new page, a page deleted
   elsewhere, both pages of a block move.
8. A record stays until each of its pages is done. A page belongs to one record
   at a time: an operation that takes a page over takes it out of the older
   record, and its own record does not go before that. The format of the record
   does not change, and no start writes a record anew: a page's number and
   version after a start are the ones its record holds.
9. A discard names the version it throws away. An answer given for another
   version decides nothing. An answer in "Unsaved changes" is for the file, the
   version and the missing file that the list showed; if one of them is no
   longer so, it decides nothing either.
10. The start says what it left: old pages that stay, and text without a file.
    An old page about which Tine asks (point 4) is named by the question.

Decision files of earlier versions are read, and stop their operation. None is
written.

Unit cost: unchanged on the way of a rename without a crash, less one read of
the new page per removed page; a save of text typed on an old page reads both
pages first. A start reads the pages of a cut-off operation
and writes nothing; the writes that follow are the running order's.

## Consequences

- The phases, the decisions, the rewrites, the durability witnesses and the
  guarded restoration of ADR 0082 are gone, and so is every page write of a
  start.
- A write that fails after a start is tried again without a new start, and any
  number of further crashes asks the same question again.
- A rename whose new name was taken while Tine was not running is not finished
  later. The user renames again.
- A new page of an operation that is deleted on another device between the crash
  and the start comes back once. A record that was finished and could not be
  removed asks once more about its page. The full list of what is taken for
  granted is in the storage contract, "Rename order".
- If the first save of text typed on a new page of a running rename fails and
  Tine dies before the next try, the next start stops the rename: the old page
  and its links stay, the typed text waits, Tine asks once. No text is lost.
- The Quint models have the rule (`settleOp`), with starts that cannot read a
  page and writes that fail after them. The Lean proof is about the earlier rule.
