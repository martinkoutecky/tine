// Private, per-webview block clipboard payload slot and cut grant.
// Never reaches the OS clipboard: text/plain + text/html remain the only OS flavors.

import type { Format, PageKind } from "../types";

export const CLIPBOARD_PAYLOAD_MAX_BLOCKS = 10_000;
export const CLIPBOARD_PAYLOAD_MAX_RAW_BYTES = 4 * 1024 * 1024;

export interface ClipboardBlock {
  /** Live store key, retained only for the first successful paste of a cut. */
  key?: string;
  raw: string;
  children: ClipboardBlock[];
  sourceFormat: Format;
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

/** O(1) per-webview ownership token for every clipboard replacement, even without a private payload. */
export function clipboardWriteRevision(): number {
  return writeRevision;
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

/** Downgrade only a matching in-memory Cut grant to Copy. The caller decides
 * whether the source still qualifies. This leaves OS clipboard text and source
 * blocks alone; stale/missing grants are O(1) no-ops. */
export function cancelClipboardCutGrant(expectedGeneration: number): void {
  consumeClipboardCutGrant(expectedGeneration);
}
