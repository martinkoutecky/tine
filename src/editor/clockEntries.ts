// "Edit clock entries" (GH #975). The LOGBOOK drawer stays hidden while typing,
// as in Logseq; this one command opens a block's editor with the drawer in its
// text. What the editor's text holds is its hide policy, clockEntriesView's.
import { createComputed, createRoot } from "solid-js";
import { registerCommands } from "../actions";
import { blockWritable, editingId, endEdit, loadedPage, node, startEditing } from "../document";
import { clockEntriesView, type HidePolicy, type PropFormat } from "../text";
import { cm6EditorEnabled } from "./cm6Setting";
import { cellHost } from "./hosts";

// The block being edited for its clock entries, until editing leaves it. Every editor of
// that block opens the same way: a block shown in two panes has an editor in each.
let opened: { id: string; hide: HidePolicy } | null = null;
createRoot(() => createComputed(() => { if (editingId() !== opened?.id) opened = null; }));
const formatOf = (page: string): PropFormat => loadedPage(page)?.format === "org" ? "org" : "md";

/** The command for block `id`, or null where it does not apply: it needs a
 *  writable outline block (not a sheet cell) with a LOGBOOK drawer, and the
 *  CodeMirror editor. Running it (re)opens the editor on the block with the
 *  drawer shown, the caret on its first CLOCK line. O(block bytes + depth). */
function clockEntriesCommand(id: string | null | undefined): (() => void) | null {
  const n = id ? node(id) : undefined;
  if (!id || !n || !cm6EditorEnabled() || !blockWritable(id) || !cellHost().outlineBlock(id)) return null;
  const view = clockEntriesView(n.raw, formatOf(n.page));
  return view && (() => {
    if (editingId() === id) endEdit("select-block");
    if (editingId() === id) return;
    opened = { id, hide: view.hide };
    startEditing(id, view.caret);
    if (editingId() !== id) opened = null;
  });
}

registerCommands("clock-entries", { "editor/clock-entries": clockEntriesCommand });

/** The hide policy of an editor mounting on block `id` while it is edited for its clock entries, else null. */
export const clockEntriesHide = (id: string): HidePolicy | null => opened?.id === id ? opened.hide : null;
