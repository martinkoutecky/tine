// Which block or page of the open graph a kept text (./keptText) belongs to now.
//
// While its page stays loaded a text follows its very block, whatever is typed in it. After a restart or a
// reload the block is the one with the same `id::`, or the only one on that page with the same text. Any
// other answer is no answer: the text is then in "Unsaved work" and in no box.
//
// Cost: a page is searched once per load and waiting text, never per key; a text is written again when the
// block it belongs to changes.
import { createEffect, createMemo, createRoot, untrack } from "solid-js";
import { authoredBlockId, loadedPage, node, pageInstanceGeneration } from "./document";
import { existingBlockId } from "./blockIdentity";
import { backend } from "./interface";
import { graphMeta } from "./graphSession";
import { clearOnBindingInvalidated } from "./binding";
import { bindingOwner, readOwned } from "./owned";
import { keepText, keptBox, loadKeptTexts, unreadableTexts, waitingTexts, type KeptAt, type KeptBox, type KeptPlace, type Waiting } from "./keptText";
import { msg, t } from "./i18n";
import { pushToastUnique } from "./toasts";
import { openUnsavedRecovery } from "./unsavedRecovery";
import type { BlockDto, Format } from "./types";

type Seat = { block: string; generation: number | null };
const seats = new Map<string, Seat>();
clearOnBindingInvalidated(() => seats.clear());

/** How a place names the block `id`, or the page of that name when no such block is loaded. */
export function keptAt(id: string | undefined, page?: string): KeptAt | null {
  const block = id === undefined ? undefined : node(id);
  const on = loadedPage(block?.page ?? page ?? "");
  if (!on) return null;
  if (!block) return { page: on.name, kind: on.kind };
  const authored = authoredBlockId(block.id);
  return { page: on.name, kind: on.kind, raw: block.raw, ...(authored === null ? {} : { id: authored }) };
}

const atOf = (place: KeptPlace): KeptAt | null => "at" in place ? place.at : null;

/** The block of `blocks` that `at` names, if it is certain. */
function find<T>(at: KeptAt, blocks: Iterable<T>, raw: (block: T) => string, authored: (block: T) => string | null): T | undefined {
  const same = [...blocks].filter((block) => at.id === undefined ? raw(block) === at.raw : authored(block) === at.id);
  return same.length === 1 ? same[0] : undefined;
}

function* loadedBlocks(ids: readonly string[]): Generator<string> {
  for (const id of ids) { yield id; yield* loadedBlocks(node(id)?.children ?? []); }
}
function* readBlocks(blocks: readonly BlockDto[]): Generator<BlockDto> {
  for (const block of blocks) { yield block; yield* readBlocks(block.children); }
}

function seat(text: Waiting, at: KeptAt): string | undefined {
  const was = seats.get(text.id), block = was && node(was.block);
  if (block && pageInstanceGeneration(block.page) === was.generation) return was.block;
  const page = loadedPage(at.page), generation = pageInstanceGeneration(at.page);
  if (!page || page.kind !== at.kind) return undefined;
  if (at.raw === undefined) return pageSeat(at.page);
  const found = untrack(() => find(at, loadedBlocks(page.roots), (id) => node(id)?.raw ?? "", authoredBlockId));
  if (found !== undefined) seats.set(text.id, { block: found, generation });
  return found;
}
const pageSeat = (page: string) => `page:${page}`;

/** Where each text that belongs to a loaded page is. */
const seated = createRoot(() => {
  const now = createMemo(() => {
    const found = new Map<string, string>();
    for (const text of waitingTexts()) {
      const at = atOf(text.place), block = at && seat(text, at);
      if (block) found.set(text.id, block);
    }
    return found;
  });
  // What finds the block after a restart is what the block is now.
  createEffect(() => {
    for (const text of waitingTexts()) {
      const block = now().get(text.id);
      const at = block !== undefined && node(block) ? keptAt(block) : null;
      if (at && JSON.stringify(at) !== JSON.stringify(atOf(text.place))) keepText(text.id, { ...text.place, at } as KeptPlace, text.text);
    }
  });
  return now;
});

/** The box of the block `id` (or of a page's own, by `page`) for texts that `mine` accepts. */
export function keptBoxAt(id: string | undefined, page: string | undefined, mine: (place: KeptPlace) => boolean, place: (at: KeptAt | null) => KeptPlace): KeptBox {
  const at = () => id !== undefined && node(id) ? id : page === undefined ? undefined : pageSeat(page);
  const here = (text: Waiting) => atOf(text.place) ? at() !== undefined && seated().get(text.id) === at() : at() === undefined;
  return keptBox((text) => mine(text.place) && here(text), () => place(keptAt(id, page)), (text) => {
    const block = id === undefined ? undefined : node(id);
    if (block) seats.set(text, { block: block.id, generation: pageInstanceGeneration(block.page) });
  });
}

/** Whether an unsent reply waits in the thread of the comment `root`. */
export const replyWaits = (root: string): boolean =>
  waitingTexts().some((text) => text.place.kind === "reply" && seated().get(text.id) === root);

/** Whether the place of `text` is gone, or cannot be told. Reads its page when that is not loaded. */
export async function keptPlaceGone(text: Waiting): Promise<boolean> {
  const at = atOf(text.place);
  if (!at || untrack(seated).has(text.id)) return false;
  const read = await readOwned(bindingOwner(), backend().getPage(at.page, at.kind));
  if (read.kind === "stale") return false;
  const page = read.value;
  if (!page) return true;
  if (at.raw === undefined) return false;
  const format: Format = page.format ?? "md";
  return !find(at, readBlocks(page.blocks), (block) => block.raw, (block) => existingBlockId(block.raw, format));
}

/** What a text belongs to, in words. */
export function keptPlaceName(place: KeptPlace): string {
  const page = atOf(place)?.page ?? "";
  switch (place.kind) {
    case "capture": return t("kept-text-capture", { title: place.title, named: place.title.trim() ? 1 : 0 });
    case "css": return t(place.global ? "css-global-file" : "css-graph-file");
    case "reply": return t("kept-text-reply", { page });
    case "formula": return t("kept-text-formula", { page, name: place.name ?? place.typed ?? "", filter: place.mode === "filter" ? 1 : 0 });
    case "query": return t("kept-text-query", { page, placed: page ? 1 : 0 });
    // A newer Tine's box.
    default: return t("kept-text-other");
  }
}

/** A graph was opened: name what waits and is not shown in a box of its own. */
export async function announceKeptTexts(): Promise<void> {
  const graph = graphMeta()?.key;
  await loadKeptTexts();
  const waits: Waiting[] = [];
  for (const text of untrack(waitingTexts)) {
    if (text.place.kind === "capture" || await keptPlaceGone(text).catch(() => true)) waits.push(text);
  }
  if (graphMeta()?.key !== graph) return;
  const review = { sticky: true, action: { label: msg("document-review-unsaved"), run: () => openUnsavedRecovery() } };
  if (waits.length) pushToastUnique(msg("kept-text-waits", { count: waits.length, places: waits.map((text) => keptPlaceName(text.place)).join(", ") }), "info", review);
  const bad = untrack(unreadableTexts);
  if (bad.length) pushToastUnique(msg("kept-text-unreadable", { count: bad.length, files: bad.join(", ") }), "error", review);
}

