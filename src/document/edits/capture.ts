import { localDayKey, parseJournalTitle } from "../../journal";
import { operation, type CaptureCommand } from "../../names";
import { fitsUnderDepthCap, parseOutline, type OutlineNode } from "../../text";
import { type Format } from "../../types";
import { bindingOwner, type Owner } from "../../owned";
import { loadedPage, formatForPage, doc } from "../model";
import { admitJournalDay, admitPageFile, reportPageLoadRefusal, type AdmittedJournalDay, type AdmittedPage } from "../workingSet";
import { holdsDayDestination } from "../dayDestination";
import { captureEmptyPage, queryBlockRaw } from "../convert";
import { pageWritable } from "./properties";
import { insertOutlineAfter, deleteBlock, ensureEmptyBlock, captureTyping } from "./blocks";
import { destinationPlaceholder } from "./carry";
import { withUndoUnit } from "../history";
import { markDirty, flushPage, baseRevFor } from "../host/wiring";

/** What a day still gets before a capture writes to it: the daily template
 *  (GH #1095), installed by its owner (graph.ts). Resolves at once without one. */
let dayTemplate: (day: number) => Promise<void> = async () => {};
export function installDayTemplate(run: (day: number) => Promise<void>): void { dayTemplate = run; }
export const templateBeforeCapture = (day: number): Promise<void> => dayTemplate(day);

/** Append a quick-capture (Logseq outline markdown, as produced by the capture
 *  window's editor — usually one bullet, but templates/multi-line paste can make
 *  several) at the END of today's journal, then flush immediately. This is the
 *  single writer for global quick-capture: routing through the live store (rather
 *  than a separate-process file append) means a capture can't race a main-view
 *  edit of today's journal into a conflict. Loads — or, if the day has no file
 *  yet, proposes — the selected day first while preserving in-progress edits.
 *  A day that is today gets its daily template first.
 *  `shape` rewrites the parsed outline before
 *  it is inserted (the configured Quick Capture template). `inserted` also gets
 *  `untouched`: whether no edit was started, ended or typed in since this call,
 *  for a caller that moves the caret to the new block. Returns whether the
 *  write reached disk. */
export async function appendToTodayJournal(
  markdown: string,
  inserted?: (name: string, ids: string[], untouched: () => boolean) => void,
  shape?: (nodes: OutlineNode[]) => OutlineNode[],
  day = localDayKey(),
): Promise<boolean> {
  const nodes = parseOutline(markdown);
  const binding = bindingOwner(), untouched = captureTyping("intent");
  await templateBeforeCapture(day);
  if (!binding()) return false;
  return captureOutlineInto(owner => admitJournalDay(day, owner, "Nothing was captured into it."), shape ? shape(nodes) : nodes,
    (ids, name) => inserted?.(name, ids, untouched));
}

/** Append `markdown` to the admitted journal through the same writer as
 *  {@link appendToTodayJournal}.
 *  `arm` runs inside the admitted read, after the page is loaded and writable
 *  and before anything is inserted, with the revision the loaded copy is based
 *  on (`null` when the day has no file yet); it may await (the share inbox
 *  persists its recovery record there) and returns false to stop without
 *  writing. The slot must still hold the day's file then, the proposal's own
 *  first save included; which bytes it is based on is the page host's check.
 *  `inserted` receives the new
 *  root block ids as soon as they are in the store, before the flush. True
 *  only once the appended block reached disk (ADR 0073). */
export async function appendToSelectedJournalDay(
  target: AdmittedJournalDay,
  markdown: string,
  arm: (before: string | null) => Promise<boolean>,
  inserted?: (ids: string[]) => void,
): Promise<boolean> {
  return captureOutlineInto(async () => target, parseOutline(markdown), inserted, async () => {
    return holdsDayDestination(loadedPage(target.name), target.target) && await arm(baseRevFor(target.name) ?? null);
  });
}

/** Replay an inbox record whose destination is a journal label. */
export async function appendToJournalDay(
  day: string,
  markdown: string,
  arm: (before: string | null) => Promise<boolean>,
  inserted?: (ids: string[]) => void,
): Promise<boolean> {
  return captureOutlineInto(owner => admitCaptureCommand(operation("capture-legacy-journal", day), owner), parseOutline(markdown), inserted, async () => {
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
  let admitted: AdmittedPage | null = null;
  return captureOutlineInto(async owner => admitted = await admitCaptureCommand(operation("capture-typed", name), owner),
    shape ? shape(nodes) : nodes, (ids, page) => inserted?.(page, ids), async () => {
      // A title that reached today's page gets the daily template first; an alias of the date reached another page.
      // The title is not looked up again: the capture stays with the page it reached.
      const date = parseJournalTitle(admitted!.name), today = localDayKey();
      if (date && localDayKey(date) === today) await templateBeforeCapture(today);
      return true;
    });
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
  return captureOutlineInto(owner => admitCaptureCommand(operation("capture-computed", name), owner), (format, roots) => {
    const raw = queryBlockRaw(query, properties, format);
    return roots.includes(raw) ? null : [{ raw, children: [] }];
  });
}

async function admitCaptureCommand(command: CaptureCommand, owner: Owner): Promise<AdmittedPage | null> {
  const { name, pageKind, followAdmitted } = command;
  const admitted = await admitPageFile(name, pageKind, owner, captureEmptyPage(name, pageKind));
  if (admitted.kind === "stale") return null;
  if (admitted.kind === "refused") {
    reportPageLoadRefusal(admitted.refusal, "Nothing was captured into it.");
    return null;
  }
  // Computed names and legacy journal labels retain their own slot after admission.
  return followAdmitted || admitted.target.name === name ? admitted.target : { name, file: null };
}

/** Append outline nodes to an admitted page and flush immediately. `inserted`
 *  gets the new roots and their working-set slot. Returns whether it landed. */
async function captureOutlineInto(
  admit: (owner: Owner) => Promise<AdmittedPage | AdmittedJournalDay | null>,
  built: OutlineNode[] | ((format: Format, roots: readonly string[]) => OutlineNode[] | null),
  inserted?: (ids: string[], page: string) => void,
  gate?: () => Promise<boolean>,
): Promise<boolean> {
  // Captured blocks land at root level, so the outline's own depth is the result's (I-22).
  const fits = (list: OutlineNode[]) => list.length > 0 && fitsUnderDepthCap(0, list);
  if (typeof built !== "function" && !fits(built)) return false;
  const owner = bindingOwner();
  const target = await admit(owner);
  if (!target || !owner()) return false;
  const written = target.name;
  if (!loadedPage(written) || !pageWritable(written)) return false;
  // A builder is spelled for the format of the page this name resolved to.
  const nodes = typeof built === "function"
    ? built(formatForPage(written), loadedPage(written)!.roots.map((id) => doc.byId[id]?.raw ?? ""))
    : built;
  // A builder answers null when what it would add is already there: nothing to write, nothing lost.
  if (nodes === null) return true;
  if (!fits(nodes)) return false;
  if (gate && (!(await gate()) || !owner())) return false;
  // Re-read after the gate's await: the page may have been reloaded meanwhile.
  const page = loadedPage(written);
  if (!page || !pageWritable(written)) return false;
  // The slot admission loaded with a file must still hold that file: a clean
  // slot can be replaced by another file of the name (a path-pinned open of a
  // duplicate day) while the gate awaited. Named writes can use a slot that
  // was empty and got its own file during the gate.
  if ("target" in target ? !holdsDayDestination(page, target.target) : target.file !== null && (page.id || null) !== target.file) return false;
  const prior = new Set(page.roots);
  const placeholder = destinationPlaceholder(written);
  if (page.roots.length && !placeholder) {
    // Append after the last top-level block (end of the page).
    if (!insertOutlineAfter(page.roots[page.roots.length - 1], nodes)) return false;
  } else {
    // Empty (or brand-new) page: append after its empty bullet, seeded here unless
    // the page has it already, then drop the bullet — reuses insertOutlineAfter's subtree creation
    // rather than a bespoke root builder. One undo unit: the anchor/insert/delete
    // sequence used to push three undo entries, so one undo left the anchor + row
    // behind (Phase-6 review finding, validated).
    const seeded = withUndoUnit("capture", [written], () => {
      const anchor = placeholder ?? ensureEmptyBlock(written);
      if (!anchor) return false;
      markDirty(written, "insert-blocks");
      if (!insertOutlineAfter(anchor, nodes)) return false;
      deleteBlock(anchor);
      return true;
    });
    if (!seeded) return false;
  }
  inserted?.(loadedPage(written)?.roots.filter((id) => !prior.has(id)) ?? [], written);
  const saved = await flushPage(written);
  return owner() && saved;
}
