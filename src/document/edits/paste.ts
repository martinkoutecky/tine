import { msg } from "../../i18n";
import { type Format } from "../../types";
import { splitProps, HIDE_ALL, HIDE_ID, joinProps, BUILTIN_HIDE, splitLogbook, isEditorEmpty } from "../../editor/properties";
import { type ClipboardBlock, type ClipboardPayloadSlot, consumeClipboardCutGrant } from "../../clipboard";
import { doc, Node, formatForPage, freshId, setDoc, hasLoadedIdentityCollision, loadedIdentityCollisions } from "../model";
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
import { blockRegions } from "../../render/parse";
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

type ClipboardProperty = { key: string; value: string };

function primaryRows(raw: string, format: Format) {
  const regions = blockRegions(raw, format);
  if (regions.quarantined) throw new Error("Clipboard paste refused: block parsing is quarantined");
  return regions.properties.filter((property) => property.primary);
}

/** Each primary row's key and the text paste has always read for its id and fold: after the delimiter, less the
 *  whitespace Rust's `trim` drops (JavaScript's but U+FEFF, and U+0085; none when that is all the line holds), to
 *  the line end, `trimStart`. */
function clipboardRowTexts(raw: string, format: Format): ClipboardProperty[] {
  const bytes = new TextEncoder().encode(raw);
  const decoder = new TextDecoder();
  const delimiter = format === "org" ? 1 : 2;
  return primaryRows(raw, format).map((property) => {
    const rest = decoder.decode(bytes.subarray(property.key_range[1] + delimiter, property.line[1]))
      .replace(/\r?\n$/, "");
    return { key: property.key, value: (rest.replace(/^(?:[^\S\uFEFF]|\u0085)+/, "") || rest).trimStart() };
  });
}

export function clipboardIdsForBlock(block: ClipboardBlock): string[] {
  return clipboardRowTexts(block.raw, block.sourceFormat)
    .filter((property) => property.key.toLowerCase() === "id")
    .map((property) => property.value.trim());
}

/** Check pasted IDs against loaded blocks and backend resolveBlocks calls of
 * at most 128 IDs each. Total work grows with pasted IDs. No-ID input returns a copy synchronously (or [] for a
 * missing target). Lookup failure strips all IDs; retired authority returns
 * null. */
export function sanitizeOutlineIdsForPaste(
  targetId: string,
  nodes: readonly OutlineNode[],
): OutlineNode[] | Promise<OutlineNode[] | null> {
  const target = doc.byId[targetId];
  if (!target) return [];
  const format = formatForPage(target.page);
  const ids = new Set<string>();
  const visit = (node: OutlineNode): void => {
    for (const id of clipboardIdsForBlock({ raw: node.raw, sourceFormat: format, children: [] })) ids.add(id.toLowerCase());
    node.children.forEach(visit);
  };
  nodes.forEach(visit);
  if (!ids.size) return [...nodes];
  const authority = captureClipboardPasteAuthority(targetId);
  if (!authority) return Promise.resolve(null);
  const owner = ownedWhen(() => clipboardPasteAuthorityCurrent(authority));
  return (async () => {
    const unique = [...ids];
    const collisions = new Set<string>();
    try {
      const matches = await resolvePastedIds(owner, unique);
      if (matches === null) return null;
      for (let i = 0; i < unique.length; i++) if (matches[i] !== null) collisions.add(unique[i]);
    } catch {
      // An uncertain ID cannot safely be copied into the graph.
      unique.forEach((id) => collisions.add(id));
    }
    if (!owner()) return null;
    loadedIdentityCollisions(unique).forEach((id) => collisions.add(id));
    const clean = (node: OutlineNode): OutlineNode => {
      const blockIds = clipboardIdsForBlock({ raw: node.raw, sourceFormat: format, children: [] });
      return {
        raw: blockIds.some((id) => collisions.has(id.toLowerCase()))
          ? splitProps(node.raw, HIDE_ID, format).visible : node.raw,
        children: node.children.map(clean),
      };
    };
    return nodes.map(clean);
  })();
}

function clipboardRawForTarget(
  block: ClipboardBlock,
  targetFormat: Format,
  preserveIds: boolean,
): string {
  if (block.sourceFormat === targetFormat) {
    return preserveIds
      ? block.raw
      : splitProps(block.raw, HIDE_ID, block.sourceFormat).visible;
  }

  // splitProps/joinProps classify metadata but deliberately do not translate
  // syntax. Map the ordered key/value stream explicitly so every property keeps
  // its relative order across Markdown `key:: value` and Org drawer forms.
  const parts = splitProps(block.raw, HIDE_ALL, block.sourceFormat);
  const drawers = splitLogbook(parts.hidden, "md").drawers;
  // A translated row is written with the value the target row reads back (`storable`), no padding.
  const properties = primaryRows(block.raw, block.sourceFormat)
    .filter((property) => preserveIds || property.key.toLowerCase() !== "id");
  const translated = properties.map(({ key, value }) => [key, storable_property_value(value)])
    .map(([key, value]) => targetFormat === "org" ? `:${key}: ${value}` : `${key}:: ${value}`).join("\n");
  return joinProps(parts.visible, [translated, drawers].filter(Boolean).join("\n"), targetFormat);
}

export function clipboardCollapsed(block: ClipboardBlock): boolean {
  return clipboardRowTexts(block.raw, block.sourceFormat)
    .some(({ key, value }) => key.toLowerCase() === "collapsed" && value.trim().toLowerCase() === "true");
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

function insertClipboardBlocksSync(
  targetId: string,
  blocks: readonly ClipboardBlock[],
  preserveIds: boolean,
  preservedIds: readonly string[],
  warnCopy: boolean,
): string | null {
  const target = doc.byId[targetId];
  if (!blocks.length || !target || !blockWritable(targetId) || bodyScopeOf(targetId) === undefined) return null;
  // Same shared ceiling as every other outline inserter (I-22): a deeper page
  // would be refused by save/page admission after the edit appeared to land.
  if (!outlineFits(targetId, blocks)) {
    pushToast(msg("paste-pasted-outline-is-too-deep"), "error");
    return null;
  }
  if (warnCopy) pushToast(msg("paste-pasted-as-a-copy-references-to-these-blocks"), "error");
  const targetFormat = formatForPage(target.page);
  const prepared = blocks.map(function prepare(block): {
    id: string;
    raw: string;
    collapsed: boolean;
    children: ReturnType<typeof prepare>[];
  } {
    const sourceIds = clipboardIdsForBlock(block);
    return {
      id: preserveIds && sourceIds.length === 1 ? sourceIds[0].toLowerCase()
        : preserveIds && block.key ? block.key : freshId(),
      raw: clipboardRawForTarget(block, targetFormat, preserveIds),
      collapsed: clipboardCollapsed(block),
      children: block.children.map(prepare),
    };
  });
  const replaceHost = target.children.length === 0
    && isEditorEmpty(target.raw, BUILTIN_HIDE, targetFormat)
    && existingBlockId(target.raw, targetFormat) === null
    && !liveDocReferences(targetId);
  const parent = target.parent;
  const pageName = target.page;
  let lastId: string | null = null;

  pushUndo("clipboard-paste", [pageName], preserveIds ? preservedIds : []);
  setDoc(produce((state) => {
    const create = (block: typeof prepared[number], blockParent: string | null): string => {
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
    ? [preserveIds ? "move-blocks" : "insert-blocks", "delete-blocks"]
    : preserveIds ? "move-blocks" : "insert-blocks");
  return lastId;
}

/** Associate an already-captured private clipboard slot with one target. The
 * wrapper is intentionally non-async: a cut grant is consumed synchronously,
 * before the returned continuation can reach retirement or any other await. */
export function pasteClipboardPayload(
  targetId: string,
  slot: ClipboardPayloadSlot,
): Promise<string | null> {
  const authority = captureClipboardPasteAuthority(targetId);
  const grant = slot.op === "cut" ? consumeClipboardCutGrant(slot.generation) : null;
  if (!authority) return Promise.resolve(null);
  const owner = ownedWhen(() => clipboardPasteAuthorityCurrent(authority));

  const idLists: string[][] = [];
  const visit = (block: ClipboardBlock) => {
    idLists.push(clipboardIdsForBlock(block));
    block.children.forEach(visit);
  };
  slot.blocks.forEach(visit);
  const ids = idLists.flat();
  const normalizedIds = ids.map((id) => id.toLowerCase());
  const idsValid = idLists.every((blockIds) => blockIds.length <= 1)
    && ids.every((id) => UUID_RE.test(id))
    && new Set(normalizedIds).size === normalizedIds.length;

  return (async () => {
    let preserveIds = !!grant
      && idsValid
      && slot.graph === authority.root;

    if (preserveIds) {
      preserveIds = await flushCutSourcePages(grant!.sourcePages);
      if (preserveIds && !owner()) return null;
    }
    if (preserveIds && normalizedIds.length) {
      try {
        const matches = await resolvePastedIds(owner, normalizedIds);
        if (matches === null) return null;
        preserveIds = matches.every((block) => block === null);
      } catch {
        preserveIds = false;
      }
    }

    // Final JS-single-thread section: every authority and retirement check is
    // synchronous and insertion follows immediately with no await boundary.
    if (!owner()) return null;
    if (preserveIds) {
      preserveIds = cutSourcePagesRetired(grant!.sourcePages)
        && !hasLoadedIdentityCollision(normalizedIds)
        && slot.blocks.every(function keysRetired(block): boolean {
          return (!block.key || !doc.byId[block.key]) && block.children.every(keysRetired);
        });
    }
    return insertClipboardBlocksSync(targetId, slot.blocks, preserveIds, preserveIds ? normalizedIds : [], !!grant && !preserveIds);
  })();
}
