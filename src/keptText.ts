// The one answer to "which typed text is in no page yet": a capture or custom CSS that waits for its button.
// Such a box owns no text; it reads and writes it here (`keptBox`), so an unmounted box, a closed graph or a
// killed Tine takes nothing with it.
//
// Each text has a file in Tine's app folder (src-tauri/src/kept_text.rs), never in the graph. It is written
// at the first key and then at most once a second while typing goes on, and at once when its box is left
// (`settle`). It ends when its box or "Unsaved work" drops it: saved, filed or thrown away. Steps of one text
// never overlap, so a removal is never followed by an older write.
//
// Every change of a text is a new `rev`. Whether a file still holds what this window has seen is decided by the
// store alone, from the revisions the window names.
//
// A text belongs to the graph it was typed in, by the graph's lasting key, or to none (Quick Capture, the
// CSS for every graph). Cost: work is O(waiting texts) per key; blocks and pages write nothing here.
//
// A box has one text, from when it is opened until it is left (`KeptBox`): the one that waited for it, or the
// one begun in it at the first key. Everything it does is done to that text; it never looks for another.
import { batch, createSignal, getOwner, onCleanup, untrack, type Accessor } from "solid-js";
import { backend, isPublishedExport } from "./interface";
import { graphMeta } from "./graphSession";
import { reportUiFailure } from "./uiFailure";
import { dbg } from "./debug";
import { msg, t } from "./i18n";
import { pushToastUnique } from "./toasts";
import { openUnsavedRecovery } from "./unsavedRecovery";

/** What a text belongs to. */
export type KeptPlace =
  | { kind: "capture"; title: string }
  | { kind: "css"; global: boolean; saved: string; revision?: string | null }
  /** What this Tine cannot place: a newer one wrote it (its kind is not one of these). It stands in no box, so it is never written again. */
  | { kind: "other" };

export interface Waiting {
  /** This window's name for it; the file can get another one. */
  readonly id: string;
  /** This state of it. */
  readonly rev: string;
  /** The key of its graph, or null. */
  readonly graph: string | null;
  readonly place: KeptPlace;
  readonly text: string;
  readonly at: number;
}

/** What a text's file holds, and the step that is changing it. */
interface Kept {
  file: string;
  graph: string | null;
  /** The state that the file is known to hold. */
  holds: string | null;
  /** Every state that it can hold: that one, and those whose write was answered with an error. */
  may: Set<string>;
  failed: boolean;
  /** How many open boxes show it: another window's text does not come into them. */
  open: number;
  step?: Promise<void>;
  hurry: boolean;
  timer?: ReturnType<typeof setTimeout>;
  wrote: number;
}

const EVERY_MS = 1000;
const RETRY_MS = 5000;
const [all, setAll] = createSignal<readonly Waiting[]>([]);
const [unreadable, setUnreadable] = createSignal<readonly string[]>([]);
const files = new Map<string, Kept>();
/** How many writes and removals were answered: a listing that one of them crossed is out of date. */
let answered = 0;
let told = false;

/** The key of the graph that is open. A text typed with none open is told apart from one of no graph. */
const graphNow = () => graphMeta()?.key ?? "";
const byAge = (texts: readonly Waiting[]) => [...texts].sort((a, b) => b.at - a.at);
const ofNow = (text: { graph: string | null }) => text.graph === null || text.graph === graphNow();
const now = (id: string) => untrack(all).find((text) => text.id === id);
const newFile = () => `${crypto.randomUUID()}.json`;
/** Whether the file of `id` is as it has to be. */
const upToDate = (id: string, kept: Kept) => { const text = now(id); return text ? text.rev === kept.holds : !kept.may.size; };

/** The texts of no graph and of the open one that wait, the newest first. */
export const waitingTexts: Accessor<readonly Waiting[]> = () => byAge(all().filter(ofNow));
/** The kept files that cannot be read, or why they could not be listed. */
export const unreadableTexts = unreadable;

function change(id: string, text: Waiting | null): void {
  const rest = untrack(all).filter((one) => one.id !== id);
  setAll(text ? [...rest, text] : rest);
}

/** Keep `text` as the text `id`, or as a new one. Returns its id. */
export function keepText(id: string | undefined, place: KeptPlace, text: string): string {
  const name = id ?? newFile();
  let kept = files.get(name);
  if (!kept) {
    const graph = place.kind === "capture" || place.kind === "css" && place.global ? null : graphNow();
    files.set(name, kept = { file: name, graph, holds: null, may: new Set(), failed: false, open: 0, hurry: false, wrote: -Infinity });
  }
  change(name, { id: name, rev: crypto.randomUUID(), graph: kept.graph, place, text, at: Date.now() });
  if (!kept.step && kept.timer === undefined) later(name, kept, kept.wrote + EVERY_MS - Date.now());
  return name;
}

/** The text was saved, filed or thrown away: the state `rev` of it, when one was shown. A newer one stays. */
export function dropText(id: string, rev?: string): Promise<void> {
  if (!files.has(id) || rev !== undefined && now(id)?.rev !== rev) return Promise.resolve();
  change(id, null);
  return settle(id);
}

function later(id: string, kept: Kept, ms: number): void {
  kept.timer = setTimeout(() => { kept.timer = undefined; void run(id, kept); }, Math.max(ms, 0));
}

/** Bring the file of `id` up to date now, also with what is typed meanwhile, or fail. Never rejects. */
export async function settle(id: string): Promise<void> {
  for (;;) {
    const kept = files.get(id);
    if (!kept) return;
    kept.hurry = true;
    clearTimeout(kept.timer);
    kept.timer = undefined;
    await run(id, kept);
    if (kept.failed || files.get(id) !== kept || upToDate(id, kept)) return;
  }
}

function run(id: string, kept: Kept): Promise<void> {
  return kept.step ??= step(id, kept).then(() => { kept.failed = told = false; }, (error: unknown) => {
    kept.failed = true;
    if (!told) { told = true; reportUiFailure("kept-text", error); }
    later(id, kept, RETRY_MS);
  }).finally(() => {
    kept.step = undefined;
    kept.hurry = false;
    // Typed after the last look at it.
    if (kept.timer === undefined && files.get(id) === kept && !upToDate(id, kept)) later(id, kept, 0);
  });
}

async function step(id: string, kept: Kept): Promise<void> {
  for (;;) {
    const text = now(id);
    if (!text) {
      if (!kept.may.size) { files.delete(id); return; }
      await backend().dropKeptText(kept.graph, kept.file, [...kept.may]);
      answered++;
      kept.holds = null;
      kept.may.clear();
      continue;
    }
    const { rev, place, at } = text;
    if (rev === kept.holds) return;
    kept.wrote = Date.now();
    const was = [...kept.may];
    kept.may.add(rev);
    const written = await backend().keepText(kept.graph, { id: kept.file, rev, place, text: text.text, at }, was);
    answered++;
    kept.holds = written ? rev : null;
    kept.may = new Set(written ? [rev] : []);
    // Another window typed on from the same text: both stay, side by side.
    if (!written) { kept.file = newFile(); continue; }
    if (!kept.hurry && (now(id) ?? text).rev !== rev) {
      later(id, kept, kept.wrote + EVERY_MS - Date.now());
      return;
    }
  }
}

/** Bring every file up to date, also with what is typed meanwhile. Returns the texts that are in no file: they
 *  count as unsaved. */
export async function flushKeptTexts(): Promise<readonly Waiting[]> {
  do await Promise.all([...files.keys()].map(settle));
  while ([...files].some(([id, kept]) => !kept.failed && !upToDate(id, kept)));
  return untrack(all).filter((text) => files.get(text.id)?.failed);
}

const isText = (value: unknown): value is string => typeof value === "string";
/** The place in a file, or "other" when this Tine does not know it. */
export function placeOf(value: unknown): KeptPlace {
  const place = value as Record<string, unknown> | null;
  const known = !!place && (
    place.kind === "capture" ? isText(place.title)
    : place.kind === "css" && typeof place.global === "boolean" && isText(place.saved) && (place.revision == null || isText(place.revision)));
  return known ? value as KeptPlace : { kind: "other" };
}

type Listed = Awaited<ReturnType<ReturnType<typeof backend>["keptTexts"]>>["texts"][number];
/** Another window changed the file of the text `id`: from now on it is `text`. */
function adopt(id: string, kept: Kept, text: Listed): void {
  kept.holds = text.rev;
  kept.may = new Set([text.rev]);
  change(id, { ...text, graph: kept.graph, place: placeOf(text.place), id });
}

let listing = Promise.resolve();
/** Read what waits in the app folder for the open graph and for none, with what other windows of Tine kept
 *  or removed. Never rejects: a folder that cannot be read is named among the files that cannot. */
export function loadKeptTexts(): Promise<void> {
  return listing = listing.then(async () => {
    const graph = untrack(graphNow), graphs = graph ? [null, graph] : [null];
    if (isPublishedExport()) return;
    let asked: number, bad: string[], found: Waiting[], whole: boolean;
    do {
      asked = answered; bad = []; found = []; whole = true;
      await Promise.all(graphs.map(async (of) => {
        try {
          const { texts, unreadable } = await backend().keptTexts(of);
          bad.push(...unreadable);
          found.push(...texts.map((text) => ({ ...text, graph: of, place: placeOf(text.place) })));
        } catch (error) {
          whole = false;
          dbg(`kept texts not listed: ${String(error)}`);
          bad.push(String(error));
        }
      }));
      if (untrack(graphNow) !== graph) return;
    } while (asked !== answered);
    setUnreadable((was) => was.length === bad.length && was.every((one, i) => one === bad[i]) ? was : bad);
    // A file's name is one in its folder: that of the graph, or of the device.
    const name = (of: string | null, file: string) => JSON.stringify([of, file]);
    const there = new Map(found.map((text) => [name(text.graph, text.id), text]));
    for (const [id, kept] of [...files]) {
      const text = there.get(name(kept.graph, kept.file)), shown = now(id);
      there.delete(name(kept.graph, kept.file));
      // This window's own change is on its way to the file.
      if (kept.step || !shown || shown.rev !== kept.holds) continue;
      if (!ofNow(kept)) { clearTimeout(kept.timer); files.delete(id); change(id, null); continue; }
      if (text) {
        // An open box keeps the text it has, whatever another window makes of that file.
        if (text.rev !== kept.holds && !kept.open) adopt(id, kept, text);
      } else if (whole && graphs.some((of) => of === kept.graph) && !bad.some((file) => file.endsWith(kept.file))) { files.delete(id); change(id, null); }
    }
    for (const text of there.values()) {
      // The name can be taken: by a text of the other folder, or by this window's text that left that file when
      // another window typed on in it.
      const id = files.has(text.id) ? newFile() : text.id;
      files.set(id, { file: text.id, graph: text.graph, holds: text.rev, may: new Set([text.rev]), failed: false, open: 0, hurry: false, wrote: -Infinity });
      change(id, { ...text, id });
    }
  });
}

/** A box whose text is kept: everything that such a box asks or says. */
export interface KeptBox {
  /** For `data-typed`: only this module makes one. */
  readonly kept: "kept";
  /** Read what waits in the app folder; before `open`. */
  read(): Promise<void>;
  /** The user comes to the box: from now on it has the newest text that waits for it, or none. One that has a
   *  text keeps it. */
  open(): void;
  /** Its text. One whose text was saved, thrown away or cleared has none until it is opened again or typed in. */
  waiting: Accessor<Waiting | undefined>;
  /** What the box holds now; null when that is nothing to keep. */
  type(text: string | null, typed?: { title: string }): void;
  /** Saved, or thrown away with a visible button. */
  drop(): void;
  /** What was typed is written now. */
  write(): void;
  /** The box is left; what was typed is written now. */
  leave(): void;
}

/** The box that is opened with a text that `mine` accepts. `place` says what a new one belongs to; what is typed
 *  beside the text is added to it. Disposing the box leaves it. */
export function keptBox(mine: (text: Waiting) => boolean, place: () => KeptPlace): KeptBox {
  /** The one text; `kept` tells it from a later one whose file has the same name. */
  const [held, setHeld] = createSignal<{ id: string; kept: Kept | undefined }>();
  let shown: Kept | undefined;
  /** While the box is open, its text is no other's to change. */
  const claim = (kept: Kept | undefined) => { if (shown) shown.open--; shown = kept; if (kept) kept.open++; };
  const hold = (id: string) => { const kept = files.get(id); claim(kept); setHeld({ id, kept }); };
  const waiting = () => {
    const own = held(), text = waitingTexts().find((one) => one.id === own?.id);
    return text && files.get(text.id) === own?.kept ? text : undefined;
  };
  const write = () => { const now = untrack(held); if (now && files.get(now.id) === now.kept) void settle(now.id); };
  const leave = () => { claim(undefined); write(); };
  if (getOwner()) onCleanup(leave);
  return {
    kept: "kept", read: loadKeptTexts, waiting, write, leave,
    open() {
      const text = untrack(() => waiting() ?? waitingTexts().find(mine));
      if (text) hold(text.id);
    },
    type(text, typed) {
      const was = untrack(waiting);
      if (text === null) return this.drop();
      batch(() => hold(keepText(was?.id, { ...was?.place ?? untrack(place), ...typed } as KeptPlace, text)));
    },
    drop() { const text = untrack(waiting); if (text) void dropText(text.id); },
  };
}

/** What a text belongs to, in words. */
export function keptPlaceName({ place }: Pick<Waiting, "place">): string {
  switch (place.kind) {
    case "capture": return t("kept-text-capture", { title: place.title, named: place.title.trim() ? 1 : 0 });
    case "css": return t(place.global ? "css-global-file" : "css-graph-file");
    case "other": return t("kept-text-other");
  }
}

/** A graph was opened: name what waits and has no box in this window. */
export async function announceKeptTexts(): Promise<void> {
  const graph = graphMeta()?.key;
  await loadKeptTexts();
  if (graphMeta()?.key !== graph) return;
  const review = { sticky: true, action: { label: msg("document-review-unsaved"), run: () => openUnsavedRecovery() } };
  const waits = untrack(waitingTexts).filter(({ place }) => place.kind !== "css");
  if (waits.length) pushToastUnique(msg("kept-text-waits", { count: waits.length, places: waits.map(keptPlaceName).join(", ") }), "info", review);
  const bad = untrack(unreadableTexts);
  if (bad.length) pushToastUnique(msg("kept-text-unreadable", { count: bad.length, files: bad.join(", ") }), "error", review);
}

/** Tests start from an empty app folder. */
export function resetKeptTextsForTests(): void {
  for (const kept of files.values()) clearTimeout(kept.timer);
  files.clear(); told = false;
  setAll([]); setUnreadable([]);
}
