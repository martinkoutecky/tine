import { journalTitle, appNow } from "../../journal";
import { outlineMaxDepth, outlineDepth, outlineIntoOrg, parseOutline, type OutlineNode } from "../../text";
import { type Format, type PageKind } from "../../types";
import { bindingOwner } from "../../owned";
import { pageByName, freshId, setDoc, formatForPage, doc } from "../model";
import { admitPageFile, reportPageLoadRefusal } from "../workingSet";
import { captureEmptyPage, queryBlockRaw } from "../convert";
import { pageWritable } from "./properties";
import { insertOutlineAfter, deleteBlock } from "./blocks";
import { withUndoUnit } from "../history";
import { produce } from "solid-js/store";
import { markDirty, flushPage, baseRevFor } from "../host/wiring";

/** Append a quick-capture (Logseq outline markdown, as produced by the capture
 *  window's editor — usually one bullet, but templates/multi-line paste can make
 *  several) at the END of today's journal, then flush immediately. This is the
 *  single writer for global quick-capture: routing through the live store (rather
 *  than a separate-process file append) means a capture can't race a main-view
 *  edit of today's journal into a conflict. Loads — or, if the day has no file
 *  yet, synthesizes — the journal first; never clobbers in-progress edits and
 *  refuses (false, with a message) when another file holding today's name has
 *  unsaved input (`admitPageFile`). `shape` rewrites the parsed outline before
 *  it is inserted (the configured Quick Capture template). Returns whether the
 *  write reached disk. */
export async function appendToTodayJournal(
  markdown: string,
  inserted?: (name: string, ids: string[]) => void,
  shape?: (nodes: OutlineNode[]) => OutlineNode[],
): Promise<boolean> {
  const name = journalTitle(appNow());
  const nodes = parseOutline(markdown);
  return captureOutlineInto(name, "journal", "exact", shape ? shape(nodes) : nodes, (ids) => inserted?.(name, ids));
}

/** Append `markdown` at the END of journal `day` exactly (never a recomputed
 *  "today"), through the same single writer as {@link appendToTodayJournal}.
 *  `arm` runs inside the admitted read, after the page is loaded and writable
 *  and before anything is inserted, with the revision the loaded copy is based
 *  on (`null` when the day has no file yet); it may await (the share inbox
 *  persists its recovery record there) and returns false to stop without
 *  writing. If the revision moved while it awaited, it is asked again, so what
 *  it recorded is what the insertion followed. `inserted` receives the new
 *  root block ids as soon as they are in the store, before the flush. True
 *  only once the appended block reached disk (ADR 0073). */
export async function appendToJournalDay(
  day: string,
  markdown: string,
  arm: (before: string | null) => Promise<boolean>,
  inserted?: (ids: string[]) => void,
): Promise<boolean> {
  return captureOutlineInto(day, "journal", "exact", parseOutline(markdown), inserted, async () => {
    let before = baseRevFor(day);
    for (let attempt = 0; before !== undefined && attempt < 3; attempt++) {
      if (!(await arm(before))) return false;
      const now = baseRevFor(day);
      if (now === before) return true;
      before = now;
    }
    return false;
  });
}

/** Quick capture into a (new or existing) page the user named. The typed title
 *  writes to the page it resolves to, as a link with that text opens it (any
 *  spelling of the name, an alias, a date spelling of a journal day);
 *  `inserted` receives that page's name and the new root block ids, as soon as
 *  they are in the store and before the flush. Same single-writer guarantees as
 *  {@link appendToTodayJournal}: routes through the live store + immediate flush,
 *  so it can't race a main-view edit of the same page into a conflict. */
export async function captureToPage(
  title: string,
  markdown: string,
  inserted?: (name: string, ids: string[]) => void,
  shape?: (nodes: OutlineNode[]) => OutlineNode[],
): Promise<boolean> {
  const name = title.trim();
  if (!name) return false;
  const nodes = parseOutline(markdown);
  return captureOutlineInto(name, "page", "typed", shape ? shape(nodes) : nodes, (ids, page) => inserted?.(page, ids));
}

/** Append ONE query block (`query` macro text plus its `key:: value` properties,
 *  spelled for the page's own format) at the END of the named existing page,
 *  through the same single writer as {@link captureToPage}: the live store plus
 *  an immediate flush, so it can't race an open edit of that page. The share
 *  dialog's way of adding a definition to the exports page. True once the block
 *  reached disk. */
export async function appendQueryBlock(
  page: string,
  query: string,
  properties: ReadonlyArray<readonly [string, string]>,
): Promise<boolean> {
  const name = page.trim();
  if (!name || !query.trim()) return false;
  // The same definition already at the root is not added twice: re-sharing an unchanged selection to the same folder.
  return captureOutlineInto(name, "page", "exact", (format, roots) => {
    const raw = queryBlockRaw(query, properties, format);
    return roots.includes(raw) ? null : [{ raw, children: [] }];
  });
}

/** Append outline `nodes` at the END of the named page (loaded — or synthesized
 *  if it has no file yet — first), then flush immediately. Shared by the journal
 *  append and the new-page capture; never clobbers in-progress edits and never
 *  writes into a second file holding the name. A `typed` name (the user's
 *  spelling) writes to the page admission resolved it to; an `exact` name (a
 *  journal day, the exports page) is computed and writes to the page of that
 *  exact name. `inserted` gets the new root ids and the written page's name.
 *  One page read. Returns whether it landed. */
async function captureOutlineInto(
  name: string,
  kind: PageKind,
  spelling: "typed" | "exact",
  built: OutlineNode[] | ((format: Format, roots: readonly string[]) => OutlineNode[] | null),
  inserted?: (ids: string[], page: string) => void,
  gate?: () => Promise<boolean>,
): Promise<boolean> {
  // Captured blocks land at root level, so the outline's own depth is the result's (I-22).
  const fits = (list: OutlineNode[]) => list.length > 0 && outlineDepth(list) <= outlineMaxDepth();
  if (typeof built !== "function" && !fits(built)) return false;
  const owner = bindingOwner();
  // Admit the file the name resolves to. Another file holding the name is
  // replaced when it has no unsaved input; when it has, stop rather than append
  // into it: the capture would land where the feed does not show it and be
  // reported as saved (GH #254 family, master 7bd793bd0). Returning false keeps
  // the text in the capture window, which says so.
  const admitted = await admitPageFile(name, kind, owner, captureEmptyPage(name, kind));
  if (admitted.kind === "stale") return false;
  if (admitted.kind === "refused") {
    reportPageLoadRefusal(admitted.refusal, "Nothing was captured into it.");
    return false;
  }
  const { target } = admitted;
  const written = spelling === "typed" ? target.name : name;
  if (!pageByName(written) || !pageWritable(written)) return false;
  // A builder is spelled for the format of the page this name resolved to.
  const format = formatForPage(written);
  const nodes = typeof built === "function"
    ? built(format, pageByName(written)!.roots.map((id) => doc.byId[id]?.raw ?? ""))
    : format === "org" ? outlineIntoOrg(built) : built;
  // A builder answers null when what it would add is already there: nothing to write, nothing lost.
  if (nodes === null) return true;
  if (!fits(nodes)) return false;
  if (gate && (!(await gate()) || !owner())) return false;
  // Re-read after the gate's await: the page may have been reloaded meanwhile.
  const page = pageByName(written);
  if (!page || !pageWritable(written)) return false;
  // The slot admission loaded with a file must still hold that file: a clean
  // slot can be replaced by another file of the name (a path-pinned open of a
  // duplicate day) while the gate awaited. A slot that had no file and got its
  // own since is still the target.
  if (target.name === written && target.file !== null && (page.id || null) !== target.file) return false;
  const prior = new Set(page.roots);
  if (page.roots.length) {
    // Append after the last top-level block (end of the page).
    if (!insertOutlineAfter(page.roots[page.roots.length - 1], nodes)) return false;
  } else {
    // Empty (or brand-new) page: seed an empty anchor root, append after it, then
    // drop the anchor — reuses insertOutlineAfter's subtree creation rather than a
    // bespoke root builder. One undo unit: the anchor/insert/delete sequence used
    // to push three undo entries, so one undo left the anchor + row behind
    // (Phase-6 review finding, validated).
    const seeded = withUndoUnit("capture", [written], () => {
      const anchor = freshId();
      setDoc(
        produce((s) => {
          s.byId[anchor] = { id: anchor, raw: "", collapsed: false, parent: null, page: written, children: [] };
          s.pages[s.pages.findIndex((p) => p.name === written)].roots.push(anchor);
        })
      );
      markDirty(written, "insert-blocks");
      if (!insertOutlineAfter(anchor, nodes)) return false;
      deleteBlock(anchor);
      return true;
    });
    if (!seeded) return false;
  }
  inserted?.(pageByName(written)?.roots.filter((id) => !prior.has(id)) ?? [], written);
  const saved = await flushPage(written);
  return owner() && saved;
}
