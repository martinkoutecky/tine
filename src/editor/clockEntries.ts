// "Edit clock entries" (GH #975). The LOGBOOK drawer stays hidden while typing,
// as in Logseq; this one command opens a block's editor with the drawer in its
// text. The edit itself remembers that (`editingClockEntries`), and what the
// editor's text then holds is its hide policy, clockEntriesView's.
import { registerCommands } from "../actions";
import { blockWritable, editingId, endEdit, loadedPage, node, startEditing } from "../document";
import { clockEntriesView, type PropFormat } from "../text";
import { cm6EditorEnabled } from "./cm6Setting";
import { cellHost } from "./hosts";

/** A drawn copy of a block, as `startEditing` names it. */
type Copy = { owner: string | null; surface: string | null };
const formatOf = (page: string): PropFormat => loadedPage(page)?.format === "org" ? "org" : "md";

/** The command for block `id`, or null where it does not apply: it needs a
 *  writable outline block (not a sheet cell) with a LOGBOOK drawer, and the
 *  CodeMirror editor. Running it (re)opens the editor with the drawer shown,
 *  the caret on its first CLOCK line, on copy `at` of the block (the caller
 *  says which the user is at). O(block bytes + depth). */
function clockEntriesCommand(id: string | null | undefined, at?: Copy): (() => void) | null {
  const n = id ? node(id) : undefined;
  if (!id || !n || !cm6EditorEnabled() || !blockWritable(id) || !cellHost().outlineBlock(id)) return null;
  const { caret } = clockEntriesView(n.raw, formatOf(n.page));
  return caret === null ? null : () => {
    if (editingId() === id) endEdit("select-block");
    if (editingId() === id) return;
    startEditing(id, { start: caret, end: caret, direction: "none", clockEntries: true }, at?.owner ?? null, at?.surface ?? null);
  };
}

registerCommands("clock-entries", { "editor/clock-entries": clockEntriesCommand });
