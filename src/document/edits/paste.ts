import { msg } from "../../i18n";
import { type Format } from "../../types";
import { splitProps, HIDE_ALL, joinProps, BUILTIN_HIDE, splitLogbook, isEditorEmpty } from "../../editor/properties";
import { type ClipboardBlock, type ClipboardPayloadSlot, consumeClipboardCutGrant } from "../../clipboard";
import { doc, Node, formatForPage, freshId, setDoc, loadedPasteHolders } from "../model";
import { graphTransitioning } from "../../ui";
import { pageInstanceGeneration } from "../instance";
import { cutSourcePagesRetired, flushCutSourcePages, markDirty } from "../host/wiring";
import { graphEpoch, graphMeta } from "../../graphSession";
import { ownedWhen, readOwned } from "../../owned";
import { unwrap, produce } from "solid-js/store";
import { blockWritable } from "./properties";
import { editorOutlineRequest, outlineFits, type EditorOutlineOptions, type PendingEdit } from "./blocks";
import { outlinePasteNeeds } from "../kernel";
import { existingBlockId, UUID_RE } from "./identity";
import { pushUndo } from "../history";
import { backend } from "../../backend";
import { pushToast } from "../../toasts";
import { answeredLookups, blockClaim, blockRegions, pastePlan, type PasteLookups } from "../../render/parse";
import { storable_property_value } from "../../render/wasm/lsdoc_wasm.js";
import type { OutlineNode } from "../../editor/outline";
import { offsetInLiteral } from "../../editor/inlineLiteral";
import { bodyScopeOf } from "../commentThreads";

const ID_LOOKUP_CHUNK_SIZE = 128;

async function resolvePastedIds(owner: () => boolean, ids: readonly string[]) {
  const lookupOwner = ownedWhen(owner);
  const matches: Awaited<ReturnType<ReturnType<typeof backend>["resolveBlocks"]>> = [];
  for (let start = 0; start < ids.length; start += ID_LOOKUP_CHUNK_SIZE) {
    const chunk = ids.slice(start, start + ID_LOOKUP_CHUNK_SIZE);
    const result = await readOwned(lookupOwner, backend().resolveBlocks(chunk));
    if (result.kind === "stale") return null;
    if (result.value.length !== chunk.length) throw new Error("Incomplete block ID lookup");
    matches.push(...result.value);
  }
  return matches;
}

function primaryRows(raw: string, format: Format) {
  const regions = blockRegions(raw, format);
  if (regions.quarantined) throw new Error("Clipboard paste refused: block parsing is quarantined");
  return regions.properties.filter((property) => property.primary);
}

const lower = (id: string) => id.toLowerCase();

/** Which of `ids` (lower case, one paste's batch) a block holds: the graph (backend `resolveBlocks` calls of at most
 *  128 ids each, after a cut's sources are flushed) or a loaded block other than `except` (the host the paste
 *  replaces). Null when the paste's authority retired; a failed lookup throws, so nothing is pasted: paste never
 *  removes a row on an uncertain answer. */
async function heldOf(owner: () => boolean, ids: readonly string[], except?: string): Promise<string[] | null> {
  const matches = await resolvePastedIds(owner, ids);
  if (matches === null || !owner()) return null;
  const held = loadedPasteHolders(ids, except);
  ids.forEach((id, i) => { if (matches[i] !== null) held.add(id); });
  return [...held];
}

/** A paste one of whose blocks still claims a held id after its one removal: nothing is pasted, the clipboard keeps
 *  the blocks, and the failure goes where a failed lookup's goes. */
const refusedPaste = () => new Error("Clipboard paste refused: a block still carries an id another block holds");
/** Asks a paste makes of the graph at most: its blocks' first claims, then ids first read after a removal. */
const MAX_LOOKUPS = 2;

export type PreparedOutline = { nodes: OutlineNode[]; lookups?: PasteLookups };

/** An ordinary outline paste's ids, settled with the kernel (`outline::paste_ids`) before `insertEditorOutline`
 *  applies it with the same `edit` and `opts`: the kernel reads each block's final raw once and names the ids to ask
 *  about; each ask is one batch (`heldOf`), at most `MAX_LOOKUPS`. Input whose ids need no lookup answers
 *  synchronously ([] nodes for a missing target). A failed lookup or a refused block rejects, so nothing is pasted;
 *  retired authority returns null. */
export function sanitizeOutlineIdsForPaste(
  targetId: string,
  nodes: readonly OutlineNode[],
  edit: PendingEdit,
  opts: EditorOutlineOptions,
): PreparedOutline | Promise<PreparedOutline | null> {
  if (!doc.byId[targetId]) return { nodes: [] };
  const request = editorOutlineRequest(targetId, [...nodes], edit, opts);
  const ask = (lookups: PasteLookups) => outlinePasteNeeds({ ...request.verb, lookups }, request.pages, request.edited);
  // A refusal other than a held id is the insertion's to report: it asks again.
  const settled = (need: ReturnType<typeof ask>): PreparedOutline | null => {
    if ("refused" in need && need.refused === "id_held") throw refusedPaste();
    if ("refused" in need) return { nodes: [...nodes] };
    return "ready" in need ? { nodes: [...nodes], lookups: need.ready.lookups } : null;
  };
  const first = ask({});
  const now = settled(first);
  if (now) return now;
  const authority = captureClipboardPasteAuthority(targetId);
  if (!authority) return Promise.resolve(null);
  const owner = ownedWhen(() => clipboardPasteAuthorityCurrent(authority));
  return (async () => {
    let need = first;
    for (let asked = 0; ; asked++) {
      const done = settled(need);
      if (done) return done;
      if (!("lookup" in need) || asked === MAX_LOOKUPS) throw new Error("Incomplete block ID lookup");
      const { ids, lookups } = need.lookup;
      const held = await heldOf(owner, ids, request.reuse);
      if (held === null) return null;
      need = ask(answeredLookups(lookups, ids, held));
    }
  })();
}

/** The block's raw in the target format: as it is in the same format; across formats every primary row, its id
 *  among them, translated with the value the target row reads back (`storable`), no padding. */
function clipboardRawForTarget(block: ClipboardBlock, targetFormat: Format): string {
  if (block.sourceFormat === targetFormat) return block.raw;

  // splitProps/joinProps classify metadata but deliberately do not translate
  // syntax. Map the ordered key/value stream explicitly so every property keeps
  // its relative order across Markdown `key:: value` and Org drawer forms.
  const parts = splitProps(block.raw, HIDE_ALL, block.sourceFormat);
  const drawers = splitLogbook(parts.hidden, "md").drawers;
  const translated = primaryRows(block.raw, block.sourceFormat)
    .map(({ key, value }) => [key, storable_property_value(value)])
    .map(([key, value]) => targetFormat === "org" ? `:${key}: ${value}` : `${key}:: ${value}`).join("\n");
  return joinProps(parts.visible, [translated, drawers].filter(Boolean).join("\n"), targetFormat);
}

/** Whether any loaded block references `id` as live text: a `((id))` spelling outside literal source
 *  (a code sample that shows the spelling references nothing). A search for the one known spelling
 *  finds candidates; lsdoc, through `offsetInLiteral`, says whether a hit is literal (I-12). */
function liveDocReferences(id: string): boolean {
  const spelling = new RegExp(`\\(\\(${id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\)\\)`, "gi");
  return Object.values(doc.byId).some((node) => {
    for (const hit of node.raw.matchAll(spelling)) {
      if (!offsetInLiteral(node.raw, formatForPage(node.page), hit.index)) return true;
    }
    return false;
  });
}

interface ClipboardPasteAuthority {
  epoch: number;
  root: string;
  targetId: string;
  targetNode: Node;
  targetPage: string;
  targetGeneration: number;
}

function captureClipboardPasteAuthority(targetId: string): ClipboardPasteAuthority | null {
  const target = doc.byId[targetId];
  if (!target || graphTransitioning()) return null;
  const targetGeneration = pageInstanceGeneration(target.page);
  if (targetGeneration === null) return null;
  return {
    epoch: graphEpoch(),
    root: graphMeta()?.root ?? "",
    targetId,
    targetNode: unwrap(target),
    targetPage: target.page,
    targetGeneration,
  };
}

function clipboardPasteAuthorityCurrent(authority: ClipboardPasteAuthority): boolean {
  const target = doc.byId[authority.targetId];
  return !graphTransitioning()
    && graphEpoch() === authority.epoch
    && (graphMeta()?.root ?? "") === authority.root
    && !!target
    && unwrap(target) === authority.targetNode
    && target.page === authority.targetPage
    && pageInstanceGeneration(authority.targetPage) === authority.targetGeneration;
}

/** A pasted block as it is inserted: its live key, final raw and fold. */
type PreparedBlock = { id: string; raw: string; collapsed: boolean; children: PreparedBlock[] };

function insertClipboardBlocksSync(
  targetId: string,
  prepared: readonly PreparedBlock[],
  moved: boolean,
  preservedIds: readonly string[],
  warnCopy: boolean,
): string | null {
  const target = doc.byId[targetId];
  if (!prepared.length || !target || !blockWritable(targetId) || bodyScopeOf(targetId) === undefined) return null;
  // Same shared ceiling as every other outline inserter (I-22): a deeper page
  // would be refused by save/page admission after the edit appeared to land.
  if (!outlineFits(targetId, prepared)) {
    pushToast(msg("paste-pasted-outline-is-too-deep"), "error");
    return null;
  }
  if (warnCopy) pushToast(msg("paste-pasted-as-a-copy-references-to-these-blocks"), "error");
  const targetFormat = formatForPage(target.page);
  const replaceHost = target.children.length === 0
    && isEditorEmpty(target.raw, BUILTIN_HIDE, targetFormat)
    && existingBlockId(target.raw, targetFormat) === null
    && !liveDocReferences(targetId);
  const parent = target.parent;
  const pageName = target.page;
  let lastId: string | null = null;

  pushUndo("clipboard-paste", [pageName], moved ? preservedIds : []);
  setDoc(produce((state) => {
    const create = (block: PreparedBlock, blockParent: string | null): string => {
      const children = block.children.map((child) => create(child, block.id));
      state.byId[block.id] = {
        id: block.id,
        raw: block.raw,
        collapsed: block.collapsed,
        parent: blockParent,
        page: pageName,
        children,
      };
      return block.id;
    };
    const created = prepared.map((block) => create(block, parent));
    const siblings = parent === null
      ? state.pages[state.pages.findIndex((page) => page.name === pageName)].roots
      : state.byId[parent].children;
    const at = siblings.indexOf(targetId);
    if (replaceHost) {
      siblings.splice(at, 1, ...created);
      delete state.byId[targetId];
    } else {
      siblings.splice(at + 1, 0, ...created);
    }
    lastId = created[created.length - 1] ?? null;
  }));
  markDirty(pageName, replaceHost
    ? [moved ? "move-blocks" : "insert-blocks", "delete-blocks"]
    : moved ? "move-blocks" : "insert-blocks");
  return lastId;
}

/** Associate an already-captured private clipboard slot with one target. The
 * wrapper is intentionally non-async: a cut grant is consumed synchronously,
 * before the returned continuation can reach retirement or any other await.
 * Each block's raw is fixed in the target format first; paste's rule (`pastePlan`, document order) reads it once,
 * asks the ids it names (`heldOf`, after a cut's sources are flushed; at most `MAX_LOOKUPS` batches), and removes a
 * held id's row once; a cut source that is not retired holds its ids. A cut is a move when its grant, graph, flush,
 * retirement and key checks pass, no row was removed and, across formats, every block claims the id it claimed in
 * its source; else a copy with fresh keys. A failed graph lookup or a block still holding a held id rejects and
 * inserts nothing. */
export function pasteClipboardPayload(
  targetId: string,
  slot: ClipboardPayloadSlot,
): Promise<string | null> {
  const authority = captureClipboardPasteAuthority(targetId);
  const grant = slot.op === "cut" ? consumeClipboardCutGrant(slot.generation) : null;
  if (!authority) return Promise.resolve(null);
  const owner = ownedWhen(() => clipboardPasteAuthorityCurrent(authority));
  const targetFormat = formatForPage(doc.byId[targetId].page);
  const flat: { block: ClipboardBlock; raw: string }[] = [];
  const visit = (block: ClipboardBlock) => {
    flat.push({ block, raw: clipboardRawForTarget(block, targetFormat) });
    block.children.forEach(visit);
  };
  slot.blocks.forEach(visit);
  const raws = flat.map(({ raw }) => raw);
  const sourceId = ({ block }: (typeof flat)[number]) => blockClaim(block.raw, block.sourceFormat).id;

  return (async () => {
    const sameGraph = !!grant && slot.graph === authority.root;
    let retired = sameGraph && await flushCutSourcePages(grant!.sourcePages);
    if (sameGraph && !owner()) return null;
    let lookups: PasteLookups = {};
    let sourcesHeld = false;
    let plan = pastePlan(raws, targetFormat, lookups);
    for (let asked = 0; ; asked++) {
      // Every authority and retirement check is synchronous with the plan that ends the loop, and insertion follows
      // it with no await boundary.
      if (!owner()) return null;
      retired &&= cutSourcePagesRetired(grant!.sourcePages);
      if (sameGraph && !retired && !sourcesHeld) {
        sourcesHeld = true;
        const ids = flat.map(sourceId).filter((id): id is string => id !== null).map(lower);
        lookups = answeredLookups(lookups, [], ids);
        plan = pastePlan(raws, targetFormat, lookups);
      }
      if ("refused" in plan) throw refusedPaste();
      if ("pasted" in plan) break;
      if (asked === MAX_LOOKUPS) throw new Error("Incomplete block ID lookup");
      const held = await heldOf(owner, plan.lookup);
      if (held === null) return null;
      lookups = answeredLookups(plan.lookups, plan.lookup, held);
      plan = pastePlan(raws, targetFormat, lookups);
    }
    const pasted = plan.pasted;
    const keysRetired = slot.blocks.every(function keysRetired(block): boolean {
      return (!block.key || !doc.byId[block.key]) && block.children.every(keysRetired);
    });
    const moved = retired && keysRetired && pasted.every((p) => !p.removed)
      && flat.every((item, i) => item.block.sourceFormat === targetFormat || sourceId(item) === pasted[i].id);
    const preservedIds: string[] = [];
    let next = 0;
    const prepare = (block: ClipboardBlock): PreparedBlock => {
      const { raw, id, collapsed } = pasted[next++];
      if (moved && id) preservedIds.push(lower(id));
      return {
        id: moved && id && UUID_RE.test(id) ? lower(id) : moved && block.key ? block.key : freshId(),
        raw,
        collapsed,
        children: block.children.map(prepare),
      };
    };
    const prepared = slot.blocks.map(prepare);
    return insertClipboardBlocksSync(targetId, prepared, moved, preservedIds, !!grant && !moved);
  })();
}
