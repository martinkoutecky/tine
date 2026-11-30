import { msg } from "../../i18n";
import { prepareReferenceChangeNotice } from "./blocks";
import { existingBlockId } from "./identity";
import { captureReferenceChangeCount } from "../../toasts";
import { OutlineScope, scopedVisibleOrder } from "../tree";
import { doc, setDoc, bumpCollapseEpochs, writeRaw } from "../model";
import { applyOutlineChange, markOutlineDirty, noteOutlineRefusal, outlineChange, outlineChangePages, type OutlineChange } from "../kernel";
import { previousBodySibling } from "../bodyStructure";
import { endEdit, editingId } from "../../editorController";
import { blockWritable, rawWithHeading, type HeadingState } from "./properties";
import { formatForBlock } from "../model";
import { pushUndo } from "../history";
import { produce } from "solid-js/store";
import { cycleMarkerSmart } from "../../editor/repeat";
import { workflow, timetrackingEnabled, logbookWithSecondSupport } from "../../ui";
import { markDirty } from "../host/wiring";
import { pushToast } from "../../toasts";

// Writes over a list of blocks. The block selection that usually supplies the
// list, and what is selected afterwards, belong to the caller.

/** Cycle every non-empty block of `selected` as one document
 * transaction. Each block advances from its own current marker, so a mixed
 * selection stays mixed (plain -> open, open -> active, active -> done). The
 * operation is all-or-nothing across read-only pages. */
export function cycleTasks(selected: readonly string[]): boolean {
  const ids = selected.filter((id) => !!doc.byId[id]?.raw.trim());
  if (!ids.length || ids.some((id) => !blockWritable(id))) return false;

  const pages = [...new Set(ids.map((id) => doc.byId[id].page))];
  pushUndo("cycle-task-sel", pages);
  setDoc(
    produce((state) => {
      for (const id of ids) {
        const node = state.byId[id];
        if (!node) continue;
        // OG cycle-todos! saves through with-timetracking. Reuse the shared
        // old/new-raw transition without adding per-block undo or save work.
        const format = formatForBlock(id);
        writeRaw(state, id, cycleMarkerSmart(node.raw, workflow(), format, {
          format, enabled: timetrackingEnabled(), withSeconds: logbookWithSecondSupport(),
        }).raw);
      }
    })
  );
  // No block changes page: one independent edit per page (STEP3 §8).
  for (const page of pages) markDirty(page, "save-block");
  return true;
}

/** Run a selection's outline change: one undo entry, one store mutation, one
 *  save. A refusal stops before the undo entry. */
function commitSelectionChange(change: OutlineChange, undoKind: string): void {
  pushUndo(undoKind, outlineChangePages(change));
  applyOutlineChange(change);
  markOutlineDirty(change);
}

/** Indent the subtree roots `ids` (top-level selected blocks) under the first one's
 *  previous sibling; inside `scope`, only under a sibling visible there. */
export function indentRoots(ids: readonly string[], scope: OutlineScope | null) {
  if (!ids.length || ids.some((id) => !blockWritable(id))) return;
  const first = ids[0];
  const newParent = previousBodySibling(first);
  if (!newParent) return;
  // A view rule: inside a scope, the new parent must be visible there.
  if (scope && !scopedVisibleOrder(scope).includes(newParent)) return;
  // Structural indent is single-page ONLY. The target (newParent) is on first's
  // page; moving a block from another feed day under it would be a cross-page
  // structural move (removal-before-add hazard) — and indenting under a different
  // day's block is nonsensical anyway. So move only the selected blocks that are
  // already on the target page.
  const destPage = doc.byId[newParent].page;
  const same = ids.filter((id) => doc.byId[id]?.page === destPage);
  // The kernel refuses a page-header parent (GH #638), a cycle and the cap.
  const change = outlineChange({ verb: "indent", keys: same }, [destPage]);
  if ("refused" in change) {
    if (change.refused === "depth_cap") pushToast(msg("selection-outline-is-too-deep-to-indent"), "error");
    else noteOutlineRefusal(change.refused, "indent");
    return;
  }
  commitSelectionChange(change, "indent-sel");
  bumpCollapseEpochs([newParent]);
}

/** Outdent the subtree roots `ids`; a scope's force-expanded root keeps its children. */
export function outdentRoots(ids: readonly string[], scope: OutlineScope | null) {
  if (!ids.length || ids.some((id) => !blockWritable(id))) return;
  const parentId = doc.byId[ids[0]].parent;
  if (parentId === null) return;
  if (scope?.forceExpandedRoot === parentId) return;
  // Single-page only (see indentRoots): outdent moves blocks to the
  // grandparent, on ids[0]'s page — so restrict to the blocks already on that
  // page. A selection outdents its blocks alone (`logical`).
  const destPage = doc.byId[parentId].page;
  const same = ids.filter((id) => doc.byId[id]?.page === destPage);
  const change = outlineChange({ verb: "outdent", keys: same, logical: true }, [destPage]);
  if ("refused" in change) return;
  commitSelectionChange(change, "outdent-sel");
}

/** Delete the live subtree roots `ids` as one change. Returns the prepared
 *  reference notice for the caller to show, or null when the kernel refused. */
export function deleteRoots(ids: string[]): { tag: string; show: () => void } | null {
  const pages = [...new Set(ids.map((id) => doc.byId[id].page))];
  // One change for the whole selection — deleting each block separately fires a
  // reactive update per block (15 reflows for 15 bullets); one mutation
  // collapses it to a single update so the cut feels instant.
  const change = outlineChange({ verb: "delete", keys: ids }, pages);
  if ("refused" in change) return null;
  const notice = prepareReferenceChangeNotice(ids, true);
  pushUndo(notice.tag, pages);
  applyOutlineChange(change);
  const ed = editingId();
  if (ed && !doc.byId[ed]) endEdit("delete-selection");
  markOutlineDirty(change);
  return notice;
}

/** GH #764: merge the live blocks `ids` into the first one. Their texts follow in
 *  source preorder, including folded descendants, one line break between them;
 *  the first block keeps its place, its identity and its properties. One
 *  kernel verb (`merge_many`), one undo step, the ordinary save path. The kernel
 *  refuses, changing nothing, when a merged block's referenced `id::` would be
 *  lost (the first block already has one, or an earlier merged block's moved
 *  there), across pages, past the depth cap, and on a read-only page. A caller
 *  vets what a merge must not swallow (queries, embeds, sheets, highlights).
 *  Returns false after a refusal's toast, else the surviving block and the
 *  reference notice for the caller to show. */
export function mergeBlocks(ids: readonly string[]): { survivor: string; show: () => void } | false {
  const page = doc.byId[ids[0]].page;
  if (ids.some((id) => doc.byId[id].page !== page)) {
    pushToast(msg("selection-merge-one-page-only"), "warn");
    return false;
  }
  if (ids.some((id) => !blockWritable(id))) {
    pushToast(msg("selection-merge-read-only"), "warn");
    return false;
  }
  const [survivor, ...absorbed] = ids;
  // The same reference test as Backspace: an unknown count counts as referenced.
  const referenced = absorbed.filter((id) => {
    const durable = existingBlockId(doc.byId[id].raw, formatForBlock(id));
    if (!durable) return false;
    const count = captureReferenceChangeCount([durable]);
    return typeof count !== "number" || count > 0;
  });
  const change = outlineChange({ verb: "merge_many", survivor, absorbed, referenced }, [page]);
  if ("refused" in change) {
    if (change.refused === "depth_cap") pushToast(msg("blocks-outline-is-too-deep-to-merge"), "error");
    else if (change.refused === "referenced_identity") pushToast(msg("selection-merge-would-break-a-reference"), "error");
    else if (change.refused === "cross_page_merge") pushToast(msg("selection-merge-one-page-only"), "warn");
    else pushToast(msg("selection-merge-refused"), "error");
    return false;
  }
  const transferred = change.notices.some((n) => n.kind === "id_transferred");
  const notice = prepareReferenceChangeNotice(absorbed, false, transferred);
  pushUndo(notice.tag, outlineChangePages(change));
  applyOutlineChange(change);
  markOutlineDirty(change);
  return { survivor, show: notice.show };
}

/** Apply a heading state to `ids` as one undo step. The preflight makes a
 * mixed writable/read-only list an exact no-op. */
export function setHeadings(ids: readonly string[], state: HeadingState): boolean {
  if (!ids.length || ids.some((id) => !blockWritable(id))) return false;
  const changes = ids
    .map((id) => ({ id, page: doc.byId[id].page, raw: rawWithHeading(doc.byId[id].raw, formatForBlock(id), state) }))
    .filter((change) => change.raw !== doc.byId[change.id].raw);
  if (!changes.length) return true;
  const pages = [...new Set(changes.map((change) => change.page))];
  pushUndo("heading-selection", pages);
  setDoc(produce((stateDoc) => {
    for (const change of changes) writeRaw(stateDoc, change.id, change.raw);
  }));
  // No block changes page: one independent edit per page (STEP3 §8).
  for (const page of pages) markDirty(page, "save-block");
  return true;
}
