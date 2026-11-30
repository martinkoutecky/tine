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
import { outlineFits } from "./blocks";
import { existingBlockId, UUID_RE } from "./identity";
import { pushUndo } from "../history";
import { backend } from "../../backend";
import { pushToast } from "../../toasts";
import { blockRegions, pastedBlock, type PastedBlock } from "../../render/parse";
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

/** Every id a block of `raw` could claim, lower-cased: the ids it claims in turn when each one is held. */
function claimable(raw: string, format: Format): string[] {
  return pastedBlock(raw, format, () => true).claims.map(lower);
}

/** The ids of `nodes` (and their children) that the graph holds, lower-cased: one backend `resolveBlocks` per 128
 *  ids; null when the paste's authority retired. A failed lookup throws: paste never removes a row on an uncertain
 *  answer, so it inserts nothing. */
async function graphHolders(owner: () => boolean, ids: ReadonlySet<string>): Promise<Set<string> | null> {
  const unique = [...ids];
  const matches = unique.length ? await resolvePastedIds(owner, unique) : [];
  if (matches === null) return null;
  return new Set(unique.filter((_, i) => matches[i] !== null));
}

export type PreparedOutline = { nodes: OutlineNode[]; held: string[] };

/** The ids of an ordinary outline paste that the graph holds (backend resolveBlocks calls of at most 128 ids each,
 *  over every id a pasted block could claim); the kernel removes their rows, with the ids loaded blocks and earlier
 *  pasted blocks hold (`insertEditorOutline`'s `held`). No-ID input answers synchronously ([] nodes for a missing
 *  target). A failed lookup rejects, so nothing is pasted; retired authority returns null. */
export function sanitizeOutlineIdsForPaste(
  targetId: string,
  nodes: readonly OutlineNode[],
): PreparedOutline | Promise<PreparedOutline | null> {
  const target = doc.byId[targetId];
  if (!target) return { nodes: [], held: [] };
  const format = formatForPage(target.page);
  const ids = new Set<string>();
  const visit = (node: OutlineNode): void => {
    claimable(node.raw, format).forEach((id) => ids.add(id));
    node.children.forEach(visit);
  };
  nodes.forEach(visit);
  if (!ids.size) return { nodes: [...nodes], held: [] };
  const authority = captureClipboardPasteAuthority(targetId);
  if (!authority) return Promise.resolve(null);
  const owner = ownedWhen(() => clipboardPasteAuthorityCurrent(authority));
  return (async () => {
    const held = await graphHolders(owner, ids);
    if (held === null || !owner()) return null;
    return { nodes: [...nodes], held: [...held] };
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
 * Each block's raw is fixed in the target format first; an id is held when the graph holds it (asked after a cut's
 * sources are flushed), a loaded block holds it (its live key or the id it claims), a cut source that is not
 * retired claims it, or an earlier pasted block claims it (document order), and its row is removed
 * (`pastedBlock`). A cut is a move when its grant, graph, flush, retirement and key checks pass, no row was
 * removed and, across formats, every block claims the id it claimed in its source; else a copy with fresh keys.
 * A failed graph lookup rejects and inserts nothing. */
export function pasteClipboardPayload(
  targetId: string,
  slot: ClipboardPayloadSlot,
): Promise<string | null> {
  const authority = captureClipboardPasteAuthority(targetId);
  const grant = slot.op === "cut" ? consumeClipboardCutGrant(slot.generation) : null;
  if (!authority) return Promise.resolve(null);
  const owner = ownedWhen(() => clipboardPasteAuthorityCurrent(authority));
  const targetFormat = formatForPage(doc.byId[targetId].page);
  type Translated = { block: ClipboardBlock; raw: string; children: Translated[] };
  const translate = (block: ClipboardBlock): Translated =>
    ({ block, raw: clipboardRawForTarget(block, targetFormat), children: block.children.map(translate) });
  const translated = slot.blocks.map(translate);
  const ids = new Set<string>();
  const visit = (block: Translated) => {
    claimable(block.raw, targetFormat).forEach((id) => ids.add(id));
    block.children.forEach(visit);
  };
  translated.forEach(visit);

  return (async () => {
    const sameGraph = !!grant && slot.graph === authority.root;
    let retired = sameGraph && await flushCutSourcePages(grant!.sourcePages);
    if (sameGraph && !owner()) return null;
    const held = await graphHolders(owner, ids);
    if (held === null) return null;

    // Final JS-single-thread section: every authority and retirement check is
    // synchronous and insertion follows immediately with no await boundary.
    if (!owner()) return null;
    retired &&= cutSourcePagesRetired(grant!.sourcePages);
    const keysRetired = slot.blocks.every(function keysRetired(block): boolean {
      return (!block.key || !doc.byId[block.key]) && block.children.every(keysRetired);
    });
    if (sameGraph && !retired) {
      const visitSource = (block: ClipboardBlock) => {
        const id = pastedBlock(block.raw, block.sourceFormat, () => false).id;
        if (id) held.add(lower(id));
        block.children.forEach(visitSource);
      };
      slot.blocks.forEach(visitSource);
    }
    loadedPasteHolders([...ids]).forEach((id) => held.add(id));
    const claimed = new Set<string>();
    let removed = false;
    let sameIds = true;
    type Pasted = { block: ClipboardBlock; pasted: PastedBlock; children: Pasted[] };
    const paste = (item: Translated): Pasted => {
      const pasted = pastedBlock(item.raw, targetFormat, (id) => held.has(lower(id)) || claimed.has(lower(id)));
      if (pasted.id) claimed.add(lower(pasted.id));
      removed ||= pasted.removed;
      if (item.block.sourceFormat !== targetFormat) {
        sameIds &&= pastedBlock(item.block.raw, item.block.sourceFormat, () => false).id === pasted.id;
      }
      return { block: item.block, pasted, children: item.children.map(paste) };
    };
    const pasted = translated.map(paste);
    const moved = retired && keysRetired && !removed && sameIds;
    const preservedIds: string[] = [];
    const prepare = ({ block, pasted: { raw, id, collapsed }, children }: Pasted): PreparedBlock => {
      if (moved && id) preservedIds.push(lower(id));
      return {
        id: moved && id && UUID_RE.test(id) ? lower(id) : moved && block.key ? block.key : freshId(),
        raw,
        collapsed,
        children: children.map(prepare),
      };
    };
    const prepared = pasted.map(prepare);
    return insertClipboardBlocksSync(targetId, prepared, moved, preservedIds, !!grant && !moved);
  })();
}
