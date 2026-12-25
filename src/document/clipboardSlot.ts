// Private, per-webview block clipboard payload slot and cut grant.
// Never reaches the OS clipboard: text/plain + text/html remain the only OS flavors.

import { bindingCurrent, captureBinding } from "../binding";
import type { Format, PageKind } from "../types";

export const CLIPBOARD_PAYLOAD_MAX_BLOCKS = 10_000;
export const CLIPBOARD_PAYLOAD_MAX_RAW_BYTES = 4 * 1024 * 1024;

export interface ClipboardBlock {
  /** Live store key, retained only for the first successful paste of a cut. */
  key?: string;
  raw: string;
  children: ClipboardBlock[];
  sourceFormat: Format;
  /** With `key`: the block's marks, which its paste keeps. */
  marks: { givenAt: number; underAt: number };
}

export interface ClipboardSourcePage {
  name: string;
  kind: PageKind;
  path?: string;
  generation: number;
  /** The page host's key for the page and the window's session at the cut
   * (`stampCutSource`); a grant without them preserves no IDs (R7). */
  key?: string | null;
  session?: number;
}

export interface ClipboardPayloadData {
  blocks: ClipboardBlock[];
  sourcePages: ClipboardSourcePage[];
}

export interface ClipboardPayloadSlot extends ClipboardPayloadData {
  op: "copy" | "cut";
  generation: number;
  graph: string;
  text: string;
}

export interface ConsumedCutGrant {
  generation: number;
  sourcePages: ClipboardSourcePage[];
}

let slot: ClipboardPayloadSlot | null = null;
let nextGeneration = 0;
let writeRevision = 0;

/** Run a clipboard `write`, then act on it only while this continuation still owns the clipboard (same graph
 * binding, no newer write, same private payload): `copied` runs, and `remove` runs when `sourceCurrent()`. A stale
 * source, or a cut root that outlives `remove`, spends the matching cut grant and so leaves a copy. A rejected
 * write rejects here and removes nothing. */
export async function commitClipboardWrite(
  write: () => Promise<void>, sourceCurrent: () => boolean, remove: () => void,
  survivors?: () => boolean, copied?: () => void,
): Promise<void> {
  const binding = captureBinding();
  const pending = write();
  const token = writeRevision, generation = slot?.generation;
  await pending;
  const owned = bindingCurrent(binding) && token === writeRevision && generation === slot?.generation;
  if (owned) copied?.();
  const current = owned && sourceCurrent();
  if (current) remove();
  if (generation !== undefined && (!current || survivors?.())) consumeClipboardCutGrant(generation);
}

/** Read the live private slot. Callers must treat the returned payload as immutable. */
export function peekClipboardPayload(): ClipboardPayloadSlot | null {
  return slot;
}

/** Clear any private payload synchronously before replacing the OS clipboard. */
export function clearClipboardPayload(): void {
  slot = null;
  writeRevision++;
}

/** Publish a fresh generation for a block copy/cut and return its generation id. */
export function publishClipboardPayload(
  op: "copy" | "cut",
  graph: string,
  text: string,
  payload: ClipboardPayloadData,
): number {
  const generation = ++nextGeneration;
  slot = {
    op,
    generation,
    graph,
    text,
    blocks: payload.blocks,
    sourcePages: op === "cut" ? payload.sourcePages : [],
  };
  return generation;
}

/** Clear only a matching generation when its external OS clipboard write fails. */
export function rollbackClipboardPayload(generation: number): void {
  if (slot?.generation === generation) clearClipboardPayload();
}

/**
 * Spend a cut grant before any await. The expected generation prevents a stale
 * paste continuation from consuming a newer copy. The slot stays usable as an
 * ordinary copy payload, so a second paste is structural-only.
 */
export function consumeClipboardCutGrant(expectedGeneration: number): ConsumedCutGrant | null {
  if (!slot || slot.generation !== expectedGeneration || slot.op !== "cut") return null;
  const grant = { generation: slot.generation, sourcePages: slot.sourcePages };
  slot = { ...slot, op: "copy" };
  return grant;
}
