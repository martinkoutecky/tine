// Which block or page of the open graph a kept text (./keptText) belongs to now.
//
// As long as the window knows the very block, that block is the answer: moved by Tine, also to another page, means
// there; deleted means the place is gone, until Undo brings the block back. Only for a page loaded anew it is
// looked for, by the address that was written with the text: the block with the same `id::`, on whatever page the
// lookup of block references finds it; one without is the only one on its page with the same text. One that has a
// twin when its address is written is written as one that is found nowhere, so that the twin never gets the text.
// The address is written with the text and never by itself, so a block without `id::` that was changed or moved
// after the last key is not found any more. No answer means that the text is in "Unsaved work" and in no box.
//
// A text ends when a page that Tine wrote holds it where it was put (`put`), and waits again as soon as that cannot
// come any more.
//
// Cost: one block lookup per waiting `id::`, again when that block changes. For a block without one its page is
// searched when its address is written first or has changed, and once per load, never per key.
import { batch, createMemo, createRoot, mapArray, untrack } from "solid-js";
import { flushPage, holdBlock, loadedPage, node, resolveBlockRef, watchCapture } from "./document";
import { backend, readOr } from "./interface";
import { blockRefTarget, resolveBlockBatched } from "./resolveBatch";
import { changed } from "./changeKeys";
import { createGraphResource } from "./graphResource";
import { graphMeta } from "./graphSession";
import { clearOnBindingInvalidated } from "./binding";
import { bindingOwner, readOwned } from "./owned";
import { dropText, keepText, keptBox, loadKeptTexts, sentText, unreadableTexts, waitingTexts, type KeptAt, type KeptBox, type KeptPlace, type Waiting } from "./keptText";
import { msg, t } from "./i18n";
import { pushToastUnique } from "./toasts";
import { openUnsavedRecovery } from "./unsavedRecovery";
import type { BlockDto, PageKind } from "./types";

/** The block of a text. */
interface Seat {
  block?: ReturnType<typeof holdBlock>;
  /** Its address when a key was typed last, and what was written for it. */
  found?: string;
  at?: KeptAt;
  /** Another query there is written the same, so after the box is left the text belongs to neither. */
  unsure?: boolean;
  /** It was deleted here: one that reads the same after a load is another. */
  gone?: boolean;
}
const seats = new Map<string, Seat>();
clearOnBindingInvalidated(() => seats.clear());

const pageAt = (page: string): KeptAt | null => { const on = loadedPage(page); return on ? { on: "page", page: on.name, kind: on.kind } : null; };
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
/** The key of the block of `seat`, which was written down as `at`, while that is loaded. */
function find(seat: Seat, at: KeptAt, home: Home): string | undefined {
  const here = seat.block?.here();
  if (here !== undefined) { seat.gone = !here; return here ? seat.block!.id : undefined; }
  const page = loadedPage(at.page);
  if (at.on === "page") return page?.kind === at.kind ? pageSeat(at.page) : undefined;
  let found: string | null | undefined;
  if ("id" in at) {
    const there = home(at.id);
    found = resolveBlockRef({ uuid: at.id, page: at.page, pageKind: at.kind }) ?? (there && resolveBlockRef({ uuid: at.id, ...there }));
  } else if (page?.kind === at.kind && !seat.gone) found = only(page.roots, at.raw);
  if (found) seat.block = holdBlock(found);
  return found ?? undefined;
}
/** The address of the block that `seat` holds now. A twin's text never goes to the other one. */
function address(seat: Seat, unsure: boolean): KeptAt | undefined {
  const now = seat.block?.address();
  if (!now) return seat.at;
  const found = JSON.stringify(now);
  if (found !== seat.found || unsure !== !!seat.unsure) {
    const lost = unsure || "raw" in now && only(loadedPage(now.page)!.roots, now.raw) === undefined;
    Object.assign(seat, { found, unsure, at: lost ? { on: "block", page: now.page, kind: now.kind, id: crypto.randomUUID() } : { on: "block", ...now } });
  }
  return seat.at;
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
  return createMemo(() => {
    const found = new Map<string, string>();
    for (const text of waitingTexts()) {
      const at = atOf(text.place);
      if (!at) continue;
      let seat = seats.get(text.id);
      if (!seat) seats.set(text.id, seat = {});
      const block = find(seat, at, home);
      if (block) found.set(text.id, block);
    }
    return found;
  });
});

/** Where a text is put: into a block, or among the properties of a page. */
type Into = { kind: "block"; id: string } | { kind: "page"; name: string };
const linesOf = (into: Into | undefined) => {
  const page = into?.kind === "page" ? loadedPage(into.name) : undefined;
  return lines(page ? `${page.preBlock ?? ""}\n${node(page.roots[0])?.raw ?? ""}` : into?.kind === "block" ? node(into.id)?.raw ?? "" : "");
};
const lines = (raw: string) => raw.split("\n").map((line) => line.trimEnd()).filter(Boolean);
const count = (all: readonly string[], line: string) => all.filter((one) => one === line).length;

/** The text `id` was put `into` where `before` was. It ends once a version of the page that Tine wrote holds what
 *  came with it, and waits again at once when none can any more: undone before it was saved, or the file's version
 *  taken. What a dialog holds is in no page, and what only took something away leaves nothing to find: that ends now. */
function put(id: string, into: Into | undefined, before: readonly string[]): void {
  const now = linesOf(into), came = now.filter((line) => count(now, line) > count(before, line));
  if (!into || !came.length) return void dropText(id);
  let again = () => {};
  const watch = watchCapture(into.kind === "page" ? into.name : node(into.id)!.page, [into.kind === "page" ? "" : into.id], {
    holds: (raw) => { const held = lines(raw); return came.every((line) => count(held, line) >= count(now, line)); },
    lost: () => again(),
  });
  again = sentText(id, async () => {
    if (!watch) return false;
    const settled = watch.proved || await flushPage(watch.page);
    if (settled) watch.release();
    if (settled && !watch.proved) again();
    return watch.proved;
  });
}

export interface PlacedBox extends KeptBox {
  /** Whether the block that the box is opened on now is still the one under it, asked again after each change. */
  stands(): () => boolean;
  /** Put the text where it belongs: `write` does it, and says the new block it is in when that is not `into`.
   *  False: it was refused, and the text waits as before. */
  send(write: () => string | boolean | null, into?: Into): boolean;
  /** Tine writes the query `from` as `to`. The texts typed on `from` are typed on `to` from now on; but `made`, the
   *  one that `to` was made from, is sent with it, unless it was typed on meanwhile. */
  rewrite(from: string, to: string, write: () => void, made?: Waiting): void;
}
/** The box of the block `id` (or of a page's own, by `page`) for texts that `mine` accepts; `begin` says what a new
 *  one belongs to. `sure`: whether what `mine` compares names one box there; else the text is found by none later. */
export function keptBoxAt(id: string | undefined, page: string | undefined, mine: (place: KeptPlace) => boolean, begin: (at: KeptAt | null) => KeptPlace, sure = () => true): PlacedBox {
  const at = () => id !== undefined && node(id) ? id : page === undefined ? undefined : pageSeat(page);
  const here = (text: Waiting) => atOf(text.place) ? at() !== undefined && seated().get(text.id) === at() : at() === undefined;
  const accepts = (text: Waiting) => mine(text.place) && here(text) && !seats.get(text.id)?.unsure, waits = (text: Waiting) => accepts(text) && sure();
  const box = keptBox(waits, (text, was) => untrack(() => {
    let place = page === undefined ? null : pageAt(page);
    if (id !== undefined && node(id)) {
      let seat = seats.get(text);
      if (!seat?.block?.here()) seats.set(text, seat = { block: holdBlock(id) });
      place = address(seat, !sure()) ?? null;
    }
    return was ? { ...was, ...place && { at: place } } as KeptPlace : begin(place);
  }), here);
  const send: PlacedBox["send"] = (write, into) => {
    const text = untrack(box.waiting), before = untrack(() => linesOf(into)), wrote = write();
    if (!wrote) return false;
    if (text) untrack(() => put(text.id, typeof wrote === "string" ? { kind: "block", id: wrote } : into, before));
    return true;
  };
  return { ...box, send,
    stands() {
      if (id === undefined || !untrack(() => node(id))) return () => true;
      const seat: Seat = { block: holdBlock(id) }, at = untrack(() => address(seat, false));
      return () => !!at && find(seat, at, () => undefined) === id;
    },
    rewrite: (from, to, write, made) => batch(() => untrack(() => {
      const own = box.waiting(), alone = sure();
      const typed = waitingTexts().filter((text) => text.place.kind === "query" && text.place.saved === from && (text.id === own?.id || accepts(text)));
      const saved = made && own?.id === made.id && own.text === made.text;
      if (saved) send(() => { write(); return true; }, id === undefined ? undefined : { kind: "block", id });
      else write();
      for (const text of typed) if (!saved || text.id !== made.id) {
        // Two queries were written so, and the box holds no such text: it belongs to neither from now on.
        const lost = !alone && text.id !== own?.id, seat = seats.get(text.id);
        keepText(text.id, { ...text.place, at: seat ? address(seat, lost) ?? atOf(text.place) : null, saved: lost ? from : to } as KeptPlace, text.text, text.at);
      }
    })),
  };
}

/** A text that is named; without an id, one that is only on its way here. */
type Placed = Pick<Waiting, "place"> & { readonly id?: string };
/** The loaded page of the block, or null when the window knows that it is gone. */
const pageNow = (text: Placed) => untrack(() => {
  const block = seated().get(text.id ?? "");
  return block !== undefined ? loadedPage(node(block)?.page ?? atOf(text.place)!.page) : seats.get(text.id ?? "")?.block?.here() === false ? null : undefined;
});

/** The page that `text` belongs to now: null when its place is gone or cannot be told, undefined when it
 *  belongs to none. Reads the page of a block without `id::` when that is not loaded. */
export async function keptPage(text: Waiting): Promise<{ page: string; kind: PageKind } | null | undefined> {
  if (text.place.kind === "other") return null;
  const at = atOf(text.place);
  if (!at) return undefined;
  const on = pageNow(text);
  if (on !== undefined) return on && { page: on.name, kind: on.kind };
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
export function keptPlaceName(text: Placed): string {
  const { place } = text, page = pageNow(text)?.name ?? atOf(place)?.page ?? "";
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
  if (waits.length) pushToastUnique(msg("kept-text-waits", { count: waits.length, places: waits.map((text) => keptPlaceName(text)).join(", ") }), "info", review);
  const bad = untrack(unreadableTexts);
  if (bad.length) pushToastUnique(msg("kept-text-unreadable", { count: bad.length, files: bad.join(", ") }), "error", review);
}

