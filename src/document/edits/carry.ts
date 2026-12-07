import { leadingMarker, OPEN_MARKERS } from "../../markers";
import { doc, pageByName, setDoc } from "../model";
import { holdsDayDestination, type DayDestination } from "../../routeTypes";
import { msg } from "../../i18n";
import { pushToast } from "../../toasts";
import { pageHeaderRoot, pagePropertyEdit, pageWritable, readPageProperty } from "./properties";
import { pushUndo } from "../history";
import { produce } from "solid-js/store";
import { refuseConflictedMove, type TransferResult } from "../host/wiring";
import { applyOutlineChange, markOutlineDirty, noteOutlineRefusal, outlineChange } from "../kernel";
import { foldMarkedPageHeader, lonePlaceholder } from "../convert";
import { draftPinned } from "../workingSet";

// ---------------------------------------------------------------------------
// Carry unfinished tasks forward (B)
// ---------------------------------------------------------------------------

function isOpenTask(id: string): boolean {
  // Use the shared leading task marker recognizer.
  const m = leadingMarker(doc.byId[id]?.raw ?? "");
  return !!m && OPEN_MARKERS.has(m);
}
function subtreeHasOpenTask(id: string): boolean {
  const n = doc.byId[id];
  if (!n) return false;
  return isOpenTask(id) || n.children.some(subtreeHasOpenTask);
}
/** Collect the top-most open-task blocks in a subtree (open tasks not nested
 *  under another open task) — the pull-out unit when keepContext is off. */
function collectTopOpenTasks(id: string, acc: string[]) {
  if (isOpenTask(id)) {
    acc.push(id);
    return; // its open-task descendants travel with it
  }
  for (const c of doc.byId[id]?.children ?? []) collectTopOpenTasks(c, acc);
}

/** Carry unfinished tasks from held donors into the held receiver. Pages are
 *  processed in the given order and each batch is appended, so passing days
 *  newest→oldest puts the newest on top. `keepContext` true moves each top-level
 *  block that contains an open task whole; false pulls out just the open-task
 *  subtrees. Returns the number of blocks moved and whether the host took the
 *  move. Checks the current slots and reads only the participating trees. */
export function carryUnfinished(
  receiver: DayDestination,
  donors: readonly DayDestination[],
  keepContext: boolean,
  header: string | null
): { moved: number; persisted: Promise<boolean> } {
  const none = { moved: 0, persisted: Promise.resolve(true) };
  const refused = { moved: 0, persisted: Promise.resolve(false) };
  const today = receiver.name;
  if (!holdsDayDestination(pageByName(today), receiver)) {
    pushToast(msg("carry-receiver-unavailable", { page: today }), "error");
    return refused;
  }
  if (donors.some(donor => donor.name === today && donor.day !== receiver.day)) {
    pushToast(msg("carry-shared-journal-title", { page: today }), "error");
    return refused;
  }
  const pages = new Set(donors.filter(donor => donor.name !== today && holdsDayDestination(pageByName(donor.name), donor)).map(donor => donor.name));
  if (refuseConflictedMove([today, ...pages])) return refused;
  if (!pageWritable(today) || [...pages].some(page => !pageWritable(page))) return none;
  const keys: string[] = [];
  const sources: string[] = [];
  for (const fp of pages) {
    const before = keys.length;
    for (const id of dayMovePlan(fp).blocks) {
      if (!keepContext) collectTopOpenTasks(id, keys);
      else if (subtreeHasOpenTask(id)) keys.push(id);
    }
    if (keys.length > before) sources.push(fp);
  }
  if (!keys.length) return none;
  const change = outlineChange({ verb: "move_to_page_end", keys, page: today, lead: header || null, stub: null, placeholder: destinationPlaceholder(today) }, [today, ...sources]);
  if ("refused" in change) {
    noteOutlineRefusal(change.refused);
    return none;
  }
  pushUndo("carry", [today, ...sources]);
  applyOutlineChange(change);
  return { moved: keys.length, persisted: markOutlineDirty(change).then(Boolean) };
}

// ---------------------------------------------------------------------------
// Move a day's notes to a page (D-20261111-CMDF, D-20261115-HELP)
/** The blank placeholder of `page`'s body below a marked page header, which a
 *  move to the page's end drops ({@link lonePlaceholder}). None while the page
 *  holds text the store does not have yet (an IME composition, a sheet-cell or
 *  title draft: {@link draftPinned}): the bullet may be where it lands. */
function destinationPlaceholder(page: string): string | null {
  const p = pageByName(page);
  return p && !draftPinned(page) ? lonePlaceholder(foldMarkedPageHeader(p)?.rootIds ?? []) : null;
}

// ---------------------------------------------------------------------------

/** The day-transfer plan, the one answer to "which root of `day` is its
 *  retained header" and "which current blocks move": the header's current
 *  children (the header itself stays), then every other root; no blocks when
 *  they are all empty (nothing to move). `header`: the header the caller
 *  decided earlier, before a helper edit could empty it so that
 *  {@link pageHeaderRoot} no longer sees it; omitted, it is decided now. It is
 *  the header only while it is the day's first root. O(roots + header children). */
export type DayMovePlan = { header: string | null; blocks: string[] };
export function dayMovePlan(day: string, header?: string | null): DayMovePlan {
  const page = pageByName(day);
  if (!page) return { header: null, blocks: [] };
  const id = header === undefined ? pageHeaderRoot(page)?.id : header;
  const kept = id && page.roots[0] === id ? id : null;
  const blocks = [...(kept ? doc.byId[kept].children : []), ...page.roots.filter((r) => r !== kept)];
  const empty = (id: string): boolean => doc.byId[id]?.raw.trim() === "" && doc.byId[id].children.every(empty);
  return { header: kept, blocks: blocks.every(empty) ? [] : blocks };
}

/** A page property value a helper took from the day before the move
 *  (`before`), to be put back inside the move while the line still reads the
 *  helper's `after` (other typing stays; D-20261111-MA, MOA). */
export type PropertyPutBack = { key: string; before: string; after: string | null };

/** Move the day's blocks ({@link dayMovePlan} with `header`) after the last
 *  block of `page` (the header's children promoted to roots) and leave `stub`
 *  as the day's last block; the day keeps its header node, with `putBack`'s
 *  value restored in it. One undo step, and one transfer through the page
 *  host: the day's and the page's new text go to disk as one guarded two-page
 *  operation, a refused one is restored (carry's `persistTransfer`), the
 *  put-back with it. A page with no file gets it from that operation. Both
 *  pages must be loaded and writable; an empty placeholder block of `page` is
 *  dropped. `persisted`: the host applied it and returned the receiving file
 *  version. O(blocks of both pages): each
 *  parent's moved children are detached once. */
export function moveDayBlocks(day: string, page: string, stub: string, header?: string | null, putBack?: PropertyPutBack): { moved: number; persisted: Promise<TransferResult> } {
  const none = { moved: 0, persisted: Promise.resolve(false as const) };
  const plan = dayMovePlan(day, header);
  const ids = plan.blocks;
  if (day === page || !ids.length || !pageWritable(day) || !pageWritable(page)) return none;
  if (refuseConflictedMove([day, page])) return none;
  const change = outlineChange({ verb: "move_to_page_end", keys: ids, page, lead: null, stub, placeholder: destinationPlaceholder(page) }, [day, page]);
  if ("refused" in change) {
    noteOutlineRefusal(change.refused);
    return none;
  }
  pushUndo("move-day", [day, page]);
  const holds = putBack && (readPageProperty(day, putBack.key) ?? "").trim() === (putBack.after ?? "").trim();
  const restore = holds ? pagePropertyEdit(day, putBack.key, putBack.before, plan.header ? doc.byId[plan.header] : null) : null;
  applyOutlineChange(change);
  if (restore) setDoc(produce(restore));
  return { moved: ids.length, persisted: markOutlineDirty(change) };
}
