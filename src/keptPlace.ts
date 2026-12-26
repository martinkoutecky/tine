// Which block or page of the open graph a kept text (./keptText) belongs to now.
//
// While its page stays loaded a text follows its very block, whatever is typed in it. After a restart or a
// reload the block is the one with the same `id::`, on whatever page the lookup of block references finds it;
// a block without one is the only one on its page with the same text. Any other answer is no answer: the text
// is then in "Unsaved work" and in no box.
//
// Cost: one block lookup per waiting `id::`, again when that block changes. For a block without one a page is
// searched once per load and waiting text, never per key, and the text is written again when the block changes.
import { createEffect, createMemo, createRoot, mapArray, untrack } from "solid-js";
import { authoredBlockId, loadedPage, node, pageInstanceGeneration, resolveBlockRef } from "./document";
import { backend, readOr } from "./interface";
import { blockRefTarget, resolveBlockBatched } from "./resolveBatch";
import { changed } from "./changeKeys";
import { createGraphResource } from "./graphResource";
import { graphMeta } from "./graphSession";
import { clearOnBindingInvalidated } from "./binding";
import { bindingOwner, readOwned } from "./owned";
import { keepText, keptBox, loadKeptTexts, unreadableTexts, waitingTexts, type KeptAt, type KeptBox, type KeptPlace, type Waiting } from "./keptText";
import { msg, t } from "./i18n";
import { pushToastUnique } from "./toasts";
import { openUnsavedRecovery } from "./unsavedRecovery";
import type { BlockDto, PageKind } from "./types";

type Seat = { block: string; generation: number | null };
const seats = new Map<string, Seat>();
clearOnBindingInvalidated(() => seats.clear());

/** How a place names the block `id`, or the page of that name when no such block is loaded. */
export function keptAt(id: string | undefined, page?: string): KeptAt | null {
  const block = id === undefined ? undefined : node(id);
  const on = loadedPage(block?.page ?? page ?? "");
  if (!on) return null;
  const there = { page: on.name, kind: on.kind };
  if (!block) return { on: "page", ...there };
  const authored = authoredBlockId(block.id);
  return { on: "block", ...there, ...(authored === null ? { raw: block.raw } : { id: authored }) };
}

const atOf = (place: KeptPlace): KeptAt | null => "at" in place ? place.at : null;

/** The one block of `blocks` with the text `raw`. */
function only<T>(blocks: Iterable<T>, raw: string, rawOf: (block: T) => string): T | undefined {
  const same = [...blocks].filter((block) => rawOf(block) === raw);
  return same.length === 1 ? same[0] : undefined;
}

function* loadedBlocks(ids: readonly string[]): Generator<string> {
  for (const id of ids) { yield id; yield* loadedBlocks(node(id)?.children ?? []); }
}
function* readBlocks(blocks: readonly BlockDto[]): Generator<BlockDto> {
  for (const block of blocks) { yield block; yield* readBlocks(block.children); }
}

type Home = (id: string) => { page: string; pageKind: PageKind; path?: string } | undefined;
function seat(text: Waiting, at: KeptAt, home: Home): string | undefined {
  const was = seats.get(text.id), block = was && node(was.block);
  if (block && pageInstanceGeneration(block.page) === was.generation) return was.block;
  const page = loadedPage(at.page);
  if (at.on === "page") return page?.kind === at.kind ? pageSeat(at.page) : undefined;
  let found: string | null | undefined;
  if ("id" in at) {
    const there = home(at.id);
    found = resolveBlockRef({ uuid: at.id, page: at.page, pageKind: at.kind }) ?? (there && resolveBlockRef({ uuid: at.id, ...there }));
  } else if (page?.kind === at.kind) found = untrack(() => only(loadedBlocks(page.roots), at.raw, (id) => node(id)?.raw ?? ""));
  if (!found) return undefined;
  seats.set(text.id, { block: found, generation: pageInstanceGeneration(node(found).page) });
  return found;
}
const pageSeat = (page: string) => `page:${page}`;

/** Where each text that belongs to a loaded page is. */
const seated = createRoot(() => {
  const ids = createMemo(() => [...new Set(waitingTexts().flatMap(({ place }) => { const at = atOf(place); return at && "id" in at ? [at.id] : []; }))]);
  const homes = createMemo(mapArray(ids, (id) => {
    const [group] = createGraphResource(() => `${id}\0${changed(`block:${id}`)}`, () => resolveBlockBatched(id));
    return { id, group };
  }));
  const home: Home = (id) => {
    const found = homes().find((one) => one.id === id), group = found && readOr(found.group, undefined, "kept text's block");
    return group ? blockRefTarget(id, group) : undefined;
  };
  const now = createMemo(() => {
    const found = new Map<string, string>();
    for (const text of waitingTexts()) {
      const at = atOf(text.place), block = at && seat(text, at, home);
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

/** The page that `text` belongs to now: null when its place is gone or cannot be told, undefined when it
 *  belongs to none. Reads the page of a block without `id::` when that is not loaded. */
export async function keptPage(text: Waiting): Promise<{ page: string; kind: PageKind } | null | undefined> {
  if (text.place.kind === "other") return null;
  const at = atOf(text.place);
  if (!at) return undefined;
  const block = untrack(seated).get(text.id), on = block === undefined ? undefined : loadedPage(node(block)?.page ?? at.page);
  if (on) return { page: on.name, kind: on.kind };
  const owner = bindingOwner();
  if ("id" in at) {
    const found = await readOwned(owner, resolveBlockBatched(at.id));
    return found.kind === "stale" ? undefined : found.value ? { page: found.value.page, kind: found.value.kind } : null;
  }
  const read = await readOwned(owner, backend().getPage(at.page, at.kind));
  if (read.kind === "stale") return undefined;
  return read.value && (at.on === "page" || only(readBlocks(read.value.blocks), at.raw, (block) => block.raw)) ? at : null;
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
    case "other": return t("kept-text-other");
  }
}

/** A graph was opened: name what waits and is not shown in a box of its own. */
export async function announceKeptTexts(): Promise<void> {
  const graph = graphMeta()?.key;
  await loadKeptTexts();
  const waits: Waiting[] = [];
  for (const text of untrack(waitingTexts)) {
    if (text.place.kind === "capture" || await keptPage(text).then((page) => page === null, () => true)) waits.push(text);
  }
  if (graphMeta()?.key !== graph) return;
  const review = { sticky: true, action: { label: msg("document-review-unsaved"), run: () => openUnsavedRecovery() } };
  if (waits.length) pushToastUnique(msg("kept-text-waits", { count: waits.length, places: waits.map((text) => keptPlaceName(text.place)).join(", ") }), "info", review);
  const bad = untrack(unreadableTexts);
  if (bad.length) pushToastUnique(msg("kept-text-unreadable", { count: bad.length, files: bad.join(", ") }), "error", review);
}

