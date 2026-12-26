// The one answer to "which typed text is in no page yet": a reply, a capture, custom CSS, a formula or a
// query that waits for its button. Such a box owns no text; it reads and writes it here (`keptBox`), so an
// unmounted box, a closed graph or a killed Tine takes nothing with it.
//
// Each text has a file in Tine's app folder (src-tauri/src/kept_text.rs), never in the graph. It is written
// at the first key and then at most once a second while typing goes on, and at once when its box is left
// (`settle`). It ends in two ways: thrown away, or sent, and then its file goes only once what it was sent
// to is saved. Steps of one text never overlap, so a removal is never followed by an older write.
//
// A text belongs to the graph it was typed in, by the graph's lasting key, or to none (Quick Capture, the
// CSS for every graph). Cost: work is O(waiting texts) per key; blocks and pages write nothing here.
import { createMemo, createSignal, onCleanup, untrack, type Accessor } from "solid-js";
import { backend, isPublishedExport } from "./interface";
import { graphMeta } from "./graphSession";
import { reportUiFailure } from "./uiFailure";
import { dbg } from "./debug";
import type { PageKind } from "./types";

/** A block, or with no `raw` the page itself. `raw` finds a block that has no `id::` after a restart. */
export interface KeptAt { page: string; kind: PageKind; id?: string; raw?: string }
/** What a text belongs to. */
export type KeptPlace =
  | { kind: "capture"; title: string }
  | { kind: "css"; global: boolean; saved: string; revision?: string | null }
  | { kind: "reply"; at: KeptAt }
  /** `name`: the column; for a new one `typed` is the name typed so far. */
  | { kind: "formula"; at: KeptAt | null; mode: "add" | "edit" | "filter"; name?: string; typed?: string }
  /** `saved`: the query as it was, which finds the box of a query that is in no block. */
  | { kind: "query"; at: KeptAt | null; saved: string };

export interface Waiting {
  /** This window's name for it; the file can get another one. */
  readonly id: string;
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
  holds: Waiting | null;
  /** Set once sent: whether what it was sent to is saved. */
  saved?: () => Promise<boolean>;
  failed: boolean;
  step?: Promise<void>;
  hurry: boolean;
  timer?: ReturnType<typeof setTimeout>;
  wrote: number;
  /** The last change, against listings that were asked for before it. */
  changed: number;
}

const EVERY_MS = 1000;
const RETRY_MS = 5000;
const [all, setAll] = createSignal<readonly Waiting[]>([]);
const [unreadable, setUnreadable] = createSignal<readonly string[]>([]);
const files = new Map<string, Kept>();
/** The files removed since the last listing was asked for. */
const gone = new Set<string>();
let clock = 0;
let told = false;

/** The key of the graph that is open. A text typed with none open is told apart from one of no graph. */
const graphNow = () => graphMeta()?.key ?? "";
const byAge = (texts: readonly Waiting[]) => [...texts].sort((a, b) => b.at - a.at);
const ofNow = (text: { graph: string | null }) => text.graph === null || text.graph === graphNow();
const unsent = (text: Waiting) => !files.get(text.id)?.saved;

/** The texts of no graph and of the open one that wait, the newest first. */
export const waitingTexts: Accessor<readonly Waiting[]> = () => byAge(all().filter((text) => ofNow(text) && unsent(text)));
/** The kept files that cannot be read, or why they could not be listed. */
export const unreadableTexts = unreadable;

function change(id: string, text: Waiting | null): void {
  const kept = files.get(id);
  if (kept) kept.changed = ++clock;
  const rest = untrack(all).filter((one) => one.id !== id);
  setAll(text ? [...rest, text] : rest);
}

/** Keep `text` as the text `id`, or as a new one. Returns its id. */
export function keepText(id: string | undefined, place: KeptPlace, text: string): string {
  const name = id ?? crypto.randomUUID();
  let kept = files.get(name);
  if (!kept) {
    const graph = place.kind === "capture" || place.kind === "css" && place.global ? null : graphNow();
    files.set(name, kept = { file: name, graph, holds: null, failed: false, hurry: false, wrote: -Infinity, changed: 0 });
  }
  change(name, { id: name, graph: kept.graph, place, text, at: Date.now() });
  if (!kept.step && kept.timer === undefined) later(name, kept, kept.wrote + EVERY_MS - Date.now());
  return name;
}

/** The text was thrown away. */
export function dropText(id: string): Promise<void> {
  if (!files.has(id)) return Promise.resolve();
  change(id, null);
  return settle(id);
}

/** The text was sent to where `saved` answers for. It is in no box from now on, and its file goes once
 *  `saved` says yes; until then a new start offers it again. */
export function sentText(id: string, saved: () => Promise<boolean>): void {
  const kept = files.get(id);
  if (!kept) return;
  kept.saved = saved;
  setAll([...untrack(all)]);
  void settle(id);
}

function later(id: string, kept: Kept, ms: number): void {
  kept.timer = setTimeout(() => { kept.timer = undefined; void run(id, kept); }, Math.max(ms, 0));
}

/** Bring the file of `id` up to date now. Never rejects. */
export function settle(id: string): Promise<void> {
  const kept = files.get(id);
  if (!kept) return Promise.resolve();
  kept.hurry = true;
  clearTimeout(kept.timer);
  kept.timer = undefined;
  return run(id, kept);
}

function run(id: string, kept: Kept): Promise<void> {
  return kept.step ??= step(id, kept).then(() => { kept.failed = told = false; }, (error: unknown) => {
    kept.failed = true;
    if (!kept.saved && !told) { told = true; reportUiFailure("kept-text", error); }
    later(id, kept, RETRY_MS);
  }).finally(() => {
    kept.step = undefined;
    kept.hurry = false;
    // Typed after the last look at it.
    if (kept.timer === undefined && files.get(id) === kept && untrack(all).find((one) => one.id === id) !== kept.holds) later(id, kept, 0);
  });
}

const NOT_SAVED = new Error("what the text was sent to is not saved");
async function step(id: string, kept: Kept): Promise<void> {
  for (;;) {
    const text = untrack(all).find((one) => one.id === id) ?? null;
    if (text === kept.holds) {
      if (text && kept.saved) {
        if (!await kept.saved()) throw NOT_SAVED;
        change(id, null);
        continue;
      }
      if (!text) files.delete(id);
      return;
    }
    if (text) {
      kept.wrote = Date.now();
      try {
        const { place, at } = text;
        if (await backend().keepText(kept.graph, { id: kept.file, place, text: text.text, at }, kept.holds?.text)) kept.holds = text;
        // Another window typed on from the same text: both stay, side by side.
        else { kept.file = crypto.randomUUID(); kept.holds = null; continue; }
      } catch (error) {
        // Sent, and saved there: it needs no file.
        if (!kept.saved || !await kept.saved()) throw error;
        change(id, null);
        continue;
      }
      if (!kept.hurry && !kept.saved && untrack(all).find((one) => one.id === id) !== text) {
        later(id, kept, kept.wrote + EVERY_MS - Date.now());
        return;
      }
    } else {
      if (await backend().dropKeptText(kept.graph, kept.file, kept.holds!.text)) gone.add(kept.file);
      kept.holds = null;
      kept.changed = ++clock;
    }
  }
}

/** Bring every file up to date. Returns the texts that are in no file: they count as unsaved. */
export async function flushKeptTexts(): Promise<readonly Waiting[]> {
  await Promise.all([...files.keys()].map(settle));
  return untrack(all).filter((text) => files.get(text.id)?.failed && unsent(text));
}

let listing = Promise.resolve();
/** Read what waits in the app folder for the open graph and for none, with what other windows of Tine kept
 *  or removed. Never rejects: a folder that cannot be read is named among the files that cannot. */
export function loadKeptTexts(): Promise<void> {
  return listing = listing.then(async () => {
    if (isPublishedExport()) return;
    const asked = ++clock, graph = untrack(graphNow);
    // What was removed before this listing is asked for cannot be in it.
    gone.clear();
    const graphs = graph ? [null, graph] : [null];
    const bad: string[] = [], found: Waiting[] = [];
    let whole = true;
    await Promise.all(graphs.map(async (of) => {
      try {
        const { texts, unreadable } = await backend().keptTexts(of);
        bad.push(...unreadable);
        found.push(...texts.map((text) => ({ ...text, graph: of, place: text.place as KeptPlace })));
      } catch (error) {
        whole = false;
        dbg(`kept texts not listed: ${String(error)}`);
        bad.push(String(error));
      }
    }));
    if (untrack(graphNow) !== graph) return;
    setUnreadable((was) => was.length === bad.length && was.every((one, i) => one === bad[i]) ? was : bad);
    const listed = new Map(found.map((text) => [text.id, text]));
    for (const [id, kept] of [...files]) {
      const text = listed.get(kept.file);
      listed.delete(kept.file);
      const settled = !kept.step && kept.holds !== null && untrack(all).find((one) => one.id === id) === kept.holds;
      if (!settled) continue;
      if (!ofNow(kept)) { clearTimeout(kept.timer); files.delete(id); change(id, null); continue; }
      if (kept.saved || kept.changed > asked) continue;
      if (whole && !text) { files.delete(id); change(id, null); }
      else if (text && text.text !== kept.holds!.text) change(id, kept.holds = { ...text, id });
    }
    for (const text of listed.values()) {
      if (gone.has(text.id)) continue;
      // The name can be taken: this window's text left that file when another window typed on in it.
      const id = files.has(text.id) ? crypto.randomUUID() : text.id, holds = { ...text, id };
      files.set(id, { file: text.id, graph: text.graph, holds, failed: false, hurry: false, wrote: -Infinity, changed: ++clock });
      change(id, holds);
    }
  });
}

/** A box whose text is kept. */
export interface KeptBox {
  /** For `data-typed`: only this module makes one. */
  readonly kept: "kept";
  /** The newest text that waits for this box. */
  waiting: Accessor<Waiting | undefined>;
  /** Whether that text was begun before the box was opened. */
  waited: Accessor<boolean>;
  /** What the box holds now; null when that is nothing to keep. */
  type(text: string | null): void;
  /** Thrown away with a visible button. */
  drop(): void;
  sent(saved: () => Promise<boolean>): void;
  /** The box is left: what was typed is written now. */
  leave(): void;
}

/** The box that `mine` names, for text that belongs to `place`. `typed` hears the id of what is typed.
 *  Disposing the box leaves it. */
export function keptBox(mine: (text: Waiting) => boolean, place: () => KeptPlace, typed?: (id: string) => void): KeptBox {
  const waiting = createMemo(() => waitingTexts().find(mine));
  const id = () => untrack(waiting)?.id;
  const leave = () => { const now = last ?? id(); if (now) void settle(now); };
  let last: string | undefined, begun: string | undefined;
  onCleanup(leave);
  return {
    kept: "kept", waiting, leave,
    waited: () => { const now = waiting(); return !!now && now.id !== begun; },
    type(text) {
      if (text === null) return this.drop();
      const now = id() ?? (begun = crypto.randomUUID());
      typed?.(now);
      last = keepText(now, place(), text);
    },
    drop() { const now = id(); if (now) void dropText(now); },
    sent(saved) { const now = id(); if (now) sentText(now, saved); },
  };
}

/** Tests start from an empty app folder. */
export function resetKeptTextsForTests(): void {
  for (const kept of files.values()) clearTimeout(kept.timer);
  files.clear(); gone.clear(); told = false;
  setAll([]); setUnreadable([]);
}
