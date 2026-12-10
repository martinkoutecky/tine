import { msg } from "../../i18n";
import { type Format } from "../../types";
import { BUILTIN_HIDE, isEditorEmpty, offsetInLiteral } from "../../text";
import { type ClipboardBlock, type ClipboardPayloadSlot, consumeClipboardCutGrant } from "../../clipboard";
import { doc, Node, formatForPage, loadedHolders } from "../model";
import { graphTransitioning } from "../../ui";
import { pageInstanceGeneration } from "../instance";
import { cutSourcePagesRetired, flushCutSourcePages } from "../host/wiring";
import { graphEpoch, graphMeta } from "../../graphSession";
import { ownedWhen, readOwned } from "../../owned";
import { unwrap } from "solid-js/store";
import { blockWritable } from "./properties";
import { outlineFits } from "./blocks";
import { acceptedBlockIdentityClaims, existingBlockId } from "../../blockIdentity";
import { pushUndo } from "../history";
import { backend } from "../../backend";
import { pushToast } from "../../toasts";
import { blockRegions } from "../../render/parse";
import type { OutlineNode } from "../../text";
import { applyOutlineChange, markOutlineDirty, noteOutlineRefusal, outlineChange } from "../kernel";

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

/** Collect all IDs a pasted outline can claim, in each node's own format. */
export function outlineIdentityClaims(nodes: readonly OutlineNode[], format: Format): string[] {
  const ids = new Set<string>();
  const visit = (node: OutlineNode): void => {
    const source = node.format ?? format;
    if (blockRegions(node.raw, source).quarantined) throw new Error("Clipboard paste refused: block parsing is quarantined");
    for (const id of acceptedBlockIdentityClaims(node.raw, source)) ids.add(id.toLowerCase());
    node.children.forEach(visit);
  };
  nodes.forEach(visit);
  return [...ids];
}

export interface PasteIdLookup { asked: string[]; held: string[] }

async function lookupHeldPasteIds(owner: () => boolean, ids: string[]): Promise<string[] | null> {
  if (!ids.length) return [];
  try {
    const matches = await resolvePastedIds(owner, ids);
    return matches?.flatMap((match, index) => match === null ? [] : [ids[index]]) ?? null;
  } catch {
    // An uncertain ID cannot safely be copied into the graph.
    return ids;
  }
}

/** Ask the host which pasted IDs it holds, in batches of at most 128.
 * The kernel decides what to keep; retired authority returns null. */
export function lookupOutlinePasteIds(
  targetId: string,
  nodes: readonly OutlineNode[],
): PasteIdLookup | Promise<PasteIdLookup | null> {
  const target = doc.byId[targetId];
  if (!target) return Promise.resolve(null);
  const asked = outlineIdentityClaims(nodes, formatForPage(target.page));
  if (!asked.length) return { asked, held: [] };
  const authority = captureClipboardPasteAuthority(targetId);
  if (!authority) return Promise.resolve(null);
  const owner = ownedWhen(() => clipboardPasteAuthorityCurrent(authority));
  return (async () => {
    const held = await lookupHeldPasteIds(owner, asked);
    return held && owner() ? { asked, held } : null;
  })();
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

  if (!slot.blocks.length || !blockWritable(targetId)) return Promise.resolve(null);
  if (!outlineFits(targetId, slot.blocks)) {
    pushToast(msg("paste-pasted-outline-is-too-deep"), "error");
    return Promise.resolve(null);
  }
  const nodes = slot.blocks.map(function node(block: ClipboardBlock): OutlineNode {
    return { raw: block.raw, key: block.key, format: block.sourceFormat, children: block.children.map(node) };
  });
  const cut = grant && slot.graph === authority.root ? grant : null;
  const ids = cut ? outlineIdentityClaims(nodes, formatForPage(authority.targetPage)) : [];

  return (async () => {
    const flushed = cut && await flushCutSourcePages(cut.sourcePages);
    const held = flushed && ids.length ? await lookupHeldPasteIds(owner, ids) : [];

    // Final JS-single-thread section: every authority and retirement check is
    // synchronous and insertion follows immediately with no await boundary.
    if (!held || !owner() || !blockWritable(targetId)) return null;
    const move = cut && flushed && cutSourcePagesRetired(cut.sourcePages)
      && slot.blocks.every(function keysRetired(block): boolean {
        return (!block.key || !doc.byId[block.key]) && block.children.every(keysRetired);
      });
    const target = doc.byId[targetId], format = formatForPage(target.page);
    const host_referenced = !target.children.length && isEditorEmpty(target.raw, BUILTIN_HIDE, format)
      && existingBlockId(target.raw, format) === null && liveDocReferences(targetId);
    const change = outlineChange({
      verb: "insert_outline", place: { at: "after", key: targetId }, blocks: nodes, host: "if_empty",
      source: move ? "move" : "copy", host_referenced, live_ids: move ? [...held, ...loadedHolders(ids)] : [],
    }, [target.page]);
    if ("refused" in change) {
      noteOutlineRefusal(change.refused);
      return null;
    }
    if (grant && !change.movedIds) pushToast(msg("paste-pasted-as-a-copy-references-to-these-blocks"), "error");
    pushUndo("clipboard-paste", [target.page], change.movedIds ?? []);
    applyOutlineChange(change);
    markOutlineDirty(change);
    return change.focus?.key ?? null;
  })();
}
