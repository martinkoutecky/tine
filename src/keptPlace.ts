// Which block or page of the open graph a kept text (./keptText) belongs to now.
//
// As long as the window knows the very block, that block is the answer: moved, also to another page, means there;
// deleted means the place is gone, until Undo brings the block back. Only for a page loaded anew it is looked for:
// the block with the same `id::`, on whatever page the lookup of block references finds it; one without is the
// only one on its page with the same text. A block that was deleted, or that had a twin when the text was begun,
// is written down as one that is found nowhere, so that the twin never gets the text. No answer means that the
// text is in "Unsaved work" and in no box.
//
// Cost: one block lookup per waiting `id::`, again when that block changes. For a block without one its page is
// searched at the first key of a text and once per load, never per key. The text is written again when what finds
// its block changes; that is no typing, so it keeps its date.
import { createEffect, createMemo, createRoot, mapArray, untrack } from "solid-js";
import { flushPage, holdBlock, loadedPage, node, resolveBlockRef } from "./document";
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

/** The block of a text, and what found it when it was last written down. */
interface Seat { block: ReturnType<typeof holdBlock>; found: KeptAt | null }
const seats = new Map<string, Seat>();
clearOnBindingInvalidated(() => seats.clear());

const blockAt = (block: Seat["block"]): KeptAt | null => { const address = block.address(); return address && { on: "block", ...address }; };
const pageAt = (page: string): KeptAt | null => { const on = loadedPage(page); return on ? { on: "page", page: on.name, kind: on.kind } : null; };
/** An address on the page of `at` that no block has. */
const nowhere = ({ page, kind }: KeptAt): KeptAt => ({ on: "block", page, kind, id: crypto.randomUUID() });
const same = (a: KeptAt | null, b: KeptAt | null) => a === b || !!a && !!b && a.page === b.page && a.kind === b.kind && a.on === b.on
  && ("id" in a ? a.id : undefined) === ("id" in b ? b.id : undefined) && ("raw" in a ? a.raw : undefined) === ("raw" in b ? b.raw : undefined);

const atOf = (place: KeptPlace): KeptAt | null => "at" in place ? place.at : null;

/** The one block of `blocks` with the text `raw`. */
function onlyOf<T>(blocks: Iterable<T>, raw: string, rawOf: (block: T) => string): T | undefined {
  const same = [...blocks].filter((block) => rawOf(block) === raw);
  return same.length === 1 ? same[0] : undefined;
}

function* loadedBlocks(ids: readonly string[]): Generator<string> {
  for (const id of ids) { yield id; yield* loadedBlocks(node(id)?.children ?? []); }
}
function* readBlocks(blocks: readonly BlockDto[]): Generator<BlockDto> {
  for (const block of blocks) { yield block; yield* readBlocks(block.children); }
}

/** The same of the blocks loaded under `roots`. O(blocks). */
const only = (roots: readonly string[], raw: string) => untrack(() => onlyOf(loadedBlocks(roots), raw, (id) => node(id)?.raw ?? ""));

type Home = (id: string) => { page: string; pageKind: PageKind; path?: string } | undefined;
function seat(text: Waiting, at: KeptAt, home: Home): string | undefined {
  const was = seats.get(text.id)?.block, here = was?.here();
  if (here !== undefined) return here ? was!.id : undefined;
  const page = loadedPage(at.page);
  if (at.on === "page") return page?.kind === at.kind ? pageSeat(at.page) : undefined;
  let found: string | null | undefined;
  if ("id" in at) {
    const there = home(at.id);
    found = resolveBlockRef({ uuid: at.id, page: at.page, pageKind: at.kind }) ?? (there && resolveBlockRef({ uuid: at.id, ...there }));
  } else if (page?.kind === at.kind) found = only(page.roots, at.raw);
  if (!found) return undefined;
  seats.set(text.id, { block: holdBlock(found), found: at });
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
  // What finds the block after a restart is what the block is now, or nothing once it is deleted.
  createEffect(() => {
    for (const text of waitingTexts()) {
      const seat = now() && seats.get(text.id), here = seat?.block.here();
      if (!seat || here === undefined) continue;
      const found = here ? blockAt(seat.block) : null;
      if (same(found, seat.found)) continue;
      const last = seat.found ?? atOf(text.place);
      seat.found = found;
      if (found ?? last) keepText(text.id, { ...text.place, at: found ?? nowhere(last!) } as KeptPlace, text.text, text.at);
    }
  });
  return now;
});

/** The box of the block `id` (or of a page's own, by `page`) for texts that `mine` accepts; `begin` says what a new
 *  one belongs to. `sure`: whether what `mine` compares names one box there; else the text is found by none later. */
export function keptBoxAt(id: string | undefined, page: string | undefined, mine: (place: KeptPlace) => boolean, begin: (at: KeptAt | null) => KeptPlace, sure = () => true): KeptBox & {
  /** Its text was put into the block `block`, or else on the page. It ends once that is saved, and the page still is
   *  the one it was put into: not when the user takes the file's version instead, or undoes it before. */
  sentTo(block?: string): void;
} {
  const at = () => id !== undefined && node(id) ? id : page === undefined ? undefined : pageSeat(page);
  const here = (text: Waiting) => atOf(text.place) ? at() !== undefined && seated().get(text.id) === at() : at() === undefined;
  const box = keptBox((text) => mine(text.place) && sure() && here(text), (text) => {
    if (id === undefined || !node(id)) return begin(pageAt(page ?? ""));
    const block = holdBlock(id), found = untrack(() => blockAt(block));
    if (found && !untrack(sure)) return begin(nowhere(found));
    seats.set(text, { block, found });
    const twin = !!found && "raw" in found && only(loadedPage(found.page)!.roots, found.raw) === undefined;
    return begin(twin ? nowhere(found) : found);
  });
  return { ...box, sentTo(block) {
    const on = untrack(() => block !== undefined ? node(block)?.page : page), witness = block ?? (on === undefined ? undefined : loadedPage(on)?.roots[0]);
    if (on === undefined) return box.drop();
    const owner = bindingOwner(), held = witness === undefined ? undefined : holdBlock(witness);
    const there = () => owner() && (!held || untrack(held.here) === true);
    box.sent(async () => there() && await flushPage(node(block ?? "")?.page ?? on) && there());
  } };
}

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
  return read.value && (at.on === "page" || onlyOf(readBlocks(read.value.blocks), at.raw, (block) => block.raw)) ? at : null;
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

