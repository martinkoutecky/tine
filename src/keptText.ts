// The one answer to "which typed text is in no page yet": a reply, a capture, custom CSS, a formula or a
// query that waits for its button. Such a box owns no text; it reads and writes it here (`keptBox`), so an
// unmounted box, a closed graph or a killed Tine takes nothing with it.
//
// Each text has a file in Tine's app folder (src-tauri/src/kept_text.rs), never in the graph. It is written
// at the first key and then at most once a second while typing goes on, and at once when its box is left
// (`settle`). It ends in two ways: thrown away, or sent, and then its file goes only once what it was sent
// to is saved. Steps of one text never overlap, so a removal is never followed by an older write.
//
// Every change of a text or of its place is a new `rev`. Whether a file still holds what this window has seen
// is decided by the store alone, from the revisions the window names.
//
// A text belongs to the graph it was typed in, by the graph's lasting key, or to none (Quick Capture, the
// CSS for every graph). Cost: work is O(waiting texts) per key; blocks and pages write nothing here.
//
// A box has one text, from when it is opened until it is left (`KeptBox`): the one that waited for it, or the
// one begun in it at the first key. Everything it does is done to that text; it never looks for another.
import { batch, createComponent, createSignal, getOwner, onCleanup, untrack, type Accessor, type JSX } from "solid-js";
import { backend, isPublishedExport } from "./interface";
import { graphMeta } from "./graphSession";
import { reportUiFailure } from "./uiFailure";
import { dbg } from "./debug";
import { KeptDraftNotice } from "./components/KeptDraftNotice";
import type { PageKind } from "./types";

/** Where a text belongs in the graph. A block that has an `id::` is found by it wherever it is now, and `page`
 *  only says where it was; one without is found by its text `raw` on that page. */
export type KeptAt = { page: string; kind: PageKind } & ({ on: "page" } | { on: "block"; id: string } | { on: "block"; raw: string });
/** What a text belongs to. */
export type KeptPlace =
  | { kind: "capture"; title: string }
  | { kind: "css"; global: boolean; saved: string; revision?: string | null }
  | { kind: "reply"; at: KeptAt }
  /** `name`: the column; for a new one `typed` is the name typed so far. `saved`: the formula it was typed on. */
  | { kind: "formula"; at: KeptAt | null; mode: "add" | "edit" | "filter"; name?: string; typed?: string; saved?: string }
  /** `saved`: the query it was typed on, as it is written there. */
  | { kind: "query"; at: KeptAt | null; saved: string }
  /** What this Tine cannot place: a newer one wrote it. It stands in no box, so it is never written again. */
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
  /** Set once sent: whether what it was sent to is saved. */
  saved?: () => Promise<boolean>;
  failed: boolean;
  /** How many open boxes show it: another window's text does not come into them. */
  open: number;
  /** All that the file lacks is where its block is now (../keptPlace.ts). */
  followed?: boolean;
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
const unsent = (text: Waiting) => !files.get(text.id)?.saved;
const now = (id: string) => untrack(all).find((text) => text.id === id);
const newFile = () => `${crypto.randomUUID()}.json`;
/** Whether the file of `id` is as it has to be. */
const upToDate = (id: string, kept: Kept) => { const text = now(id); return text ? text.rev === kept.holds && !kept.saved : !kept.may.size; };

/** The texts of no graph and of the open one that wait, the newest first. */
export const waitingTexts: Accessor<readonly Waiting[]> = () => byAge(all().filter((text) => ofNow(text) && unsent(text)));
/** The kept files that cannot be read, or why they could not be listed. */
export const unreadableTexts = unreadable;

function change(id: string, text: Waiting | null): void {
  const rest = untrack(all).filter((one) => one.id !== id);
  setAll(text ? [...rest, text] : rest);
}

/** Keep `text` as the text `id`, or as a new one. Returns its id. `typedAt`: nothing was typed, only its place is
 *  another; it was typed then. */
export function keepText(id: string | undefined, place: KeptPlace, text: string, typedAt?: number): string {
  const name = id ?? newFile();
  let kept = files.get(name);
  if (!kept) {
    const graph = place.kind === "capture" || place.kind === "css" && place.global ? null : graphNow();
    files.set(name, kept = { file: name, graph, holds: null, may: new Set(), failed: false, open: 0, hurry: false, wrote: -Infinity });
  }
  kept.followed = typedAt !== undefined && (kept.followed || now(name)?.rev === kept.holds);
  change(name, { id: name, rev: crypto.randomUUID(), graph: kept.graph, place, text, at: typedAt ?? Date.now() });
  if (!kept.step && kept.timer === undefined) later(name, kept, kept.wrote + EVERY_MS - Date.now());
  return name;
}

/** The text was thrown away: the state `rev` of it, when one was shown. A newer one stays. */
export function dropText(id: string, rev?: string): Promise<void> {
  if (!files.has(id) || rev !== undefined && now(id)?.rev !== rev) return Promise.resolve();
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
    if (!kept.saved && !told) { told = true; reportUiFailure("kept-text", error); }
    later(id, kept, RETRY_MS);
  }).finally(() => {
    kept.step = undefined;
    kept.hurry = false;
    // Typed after the last look at it.
    if (kept.timer === undefined && files.get(id) === kept && !upToDate(id, kept)) later(id, kept, 0);
  });
}

const NOT_SAVED = new Error("what the text was sent to is not saved");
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
    if (rev === kept.holds) {
      if (!kept.saved) return;
      if (!await kept.saved()) throw NOT_SAVED;
      change(id, null);
      continue;
    }
    kept.wrote = Date.now();
    const was = [...kept.may];
    kept.may.add(rev);
    try {
      const written = await backend().keepText(kept.graph, { id: kept.file, rev, place, text: text.text, at }, was);
      answered++;
      kept.holds = written ? rev : null;
      kept.may = new Set(written ? [rev] : []);
      if (!written) {
        const theirs = kept.followed && now(id)?.rev === rev ? (await backend().keptTexts(kept.graph)).texts.find((one) => one.id === kept.file) : null;
        // Another window typed on from the same text: both stay, side by side.
        if (theirs === null || !kept.followed || now(id)?.rev !== rev) { kept.file = newFile(); continue; }
        // It only found the block too, or it typed on or ended the text: its state counts.
        if (theirs && !anothers(kept, text, theirs)) { adopt(id, kept, theirs); continue; }
        if (!theirs) { change(id, null); continue; }
        kept.holds = rev;
        kept.may = new Set([rev]);
      }
    } catch (error) {
      // Sent, and saved there: it needs no file.
      if (!kept.saved || !await kept.saved()) throw error;
      change(id, null);
      continue;
    }
    if (!kept.hurry && !kept.saved && (now(id) ?? text).rev !== rev) {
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
  return untrack(all).filter((text) => files.get(text.id)?.failed && unsent(text));
}

const isText = (value: unknown): value is string => typeof value === "string";
const maybeText = (value: unknown) => value === undefined || value === null || isText(value);
function isAt(value: unknown): value is KeptAt {
  const at = value as Record<string, unknown> | null;
  return !!at && isText(at.page) && (at.kind === "page" || at.kind === "journal")
    && (at.on === "page" || at.on === "block" && (isText(at.id) || isText(at.raw)));
}
/** The place in a file, or "other" when this Tine does not know it. */
function placeOf(value: unknown): KeptPlace {
  const place = value as Record<string, unknown> | null;
  const known = !!place && (
    place.kind === "capture" ? isText(place.title)
    : place.kind === "css" ? typeof place.global === "boolean" && isText(place.saved) && maybeText(place.revision)
    : place.kind === "reply" ? isAt(place.at)
    : place.kind === "formula" ? (place.at === null || isAt(place.at)) && ["add", "edit", "filter"].includes(place.mode as string) && maybeText(place.name) && maybeText(place.typed) && maybeText(place.saved)
    : place.kind === "query" && (place.at === null || isAt(place.at)) && isText(place.saved));
  return known ? value as KeptPlace : { kind: "other" };
}

type Listed = Awaited<ReturnType<ReturnType<typeof backend>["keptTexts"]>>["texts"][number];
/** Another window changed the file of the text `id`: from now on it is `text`. */
function adopt(id: string, kept: Kept, text: Listed): void {
  kept.holds = text.rev;
  kept.may = new Set([text.rev]);
  kept.followed = false;
  change(id, { ...text, graph: kept.graph, place: placeOf(text.place), id });
}
/** Whether an open box shows `text` and the file holds another by now. It stays as it is until the box is left. */
const anothers = (kept: Kept, text: Waiting, listed: Listed) => kept.open > 0 && listed.text !== text.text;

let listing = Promise.resolve();
/** The graph whose texts were read last. */
let listed: string | undefined;
/** Read what waits in the app folder for the open graph and for none, with what other windows of Tine kept
 *  or removed. Never rejects: a folder that cannot be read is named among the files that cannot. */
export function loadKeptTexts(): Promise<void> {
  return listing = listing.then(async () => {
    const graph = untrack(graphNow), graphs = graph ? [null, graph] : [null];
    if (isPublishedExport()) { listed = graph; return; }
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
    listed = graph;
    // A file's name is one in its folder: that of the graph, or of the device.
    const name = (of: string | null, file: string) => JSON.stringify([of, file]);
    const there = new Map(found.map((text) => [name(text.graph, text.id), text]));
    for (const [id, kept] of [...files]) {
      const text = there.get(name(kept.graph, kept.file)), shown = now(id);
      there.delete(name(kept.graph, kept.file));
      // This window's own change is on its way to the file.
      if (kept.step || !shown || shown.rev !== kept.holds) continue;
      if (!ofNow(kept)) { clearTimeout(kept.timer); files.delete(id); change(id, null); continue; }
      if (kept.saved) continue;
      if (text) {
        if (text.rev !== kept.holds && !anothers(kept, shown, text)) adopt(id, kept, text);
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

/** What is typed beside the text itself, and kept with its place. */
type TypedPlace = { title?: string; typed?: string; saved?: string };

/** A box whose text is kept: everything that such a box asks or says. */
export interface KeptBox {
  /** For `data-typed`: only this module makes one. */
  readonly kept: "kept";
  /** Read what waits in the app folder. */
  read(): Promise<void>;
  /** The user comes to the box: from now on it has the newest text that waits for it, or none. One that has a
   *  text keeps it. */
  open(): void;
  /** Its text. A box that was not opened yet shows what it would be opened with; one whose text was sent, thrown
   *  away or cleared has none until it is opened again. */
  waiting: Accessor<Waiting | undefined>;
  /** Stands over the box while its text was begun before it was opened: what is shown is not the saved version,
   *  which is one click away. `say`: what else the box knows about it: what it was typed on is another by now, and,
   *  for a query, it cannot be saved there. */
  notice(say?: () => Said | undefined): JSX.Element;
  /** What the box holds now; null when that is nothing to keep. */
  type(text: string | null, typed?: TypedPlace): void;
  /** Thrown away with a visible button. */
  drop(): void;
  sent(saved: () => Promise<boolean>): void;
  /** What was typed is written now. */
  write(): void;
  /** The box is left; what was typed is written now. */
  leave(): void;
}
export type Said = Parameters<typeof KeptDraftNotice>[0]["say"] & string;

/** The box that is opened with a text that `mine` accepts. `begin` says what a new text belongs to and hears its
 *  id; a text keeps that place for good, but for what is typed beside it. Disposing the box leaves it. One made
 *  only to ask what waits costs nothing: it owns no computation. */
export function keptBox(mine: (text: Waiting) => boolean, begin: (id: string) => KeptPlace): KeptBox {
  /** The one text; `kept` tells it from a later one whose file has the same name. Without: opened with none. */
  type Held = { id?: string; kept?: Kept; found?: boolean };
  const [held, setHeld] = createSignal<Held>();
  let opened = false, shown: Kept | undefined;
  /** While the box is open, its text is no other's to change. */
  const claim = (kept: Kept | undefined) => { if (shown) shown.open--; shown = kept; if (kept) kept.open++; };
  const hold = (id: string | undefined, found: boolean) => {
    const kept = id === undefined ? undefined : files.get(id);
    claim(opened ? kept : undefined);
    setHeld(id === undefined ? {} : { id, kept, found });
  };
  const waiting = () => {
    const texts = waitingTexts(), own = held();
    if (!own) return texts.find(mine);
    return own.id !== undefined && files.get(own.id) === own.kept ? texts.find((text) => text.id === own.id) : undefined;
  };
  /** Its text now; one that is only shown so far becomes its text. */
  const own = () => { const text = untrack(waiting); if (text && !untrack(held)) hold(text.id, true); return text; };
  const take = () => { const text = untrack(waitingTexts).find((one) => untrack(() => mine(one))); hold(text?.id, true); };
  const write = () => { const now = untrack(held); if (now?.id !== undefined && files.get(now.id) === now.kept) void settle(now.id); };
  const leave = () => {
    opened = false;
    claim(undefined);
    write();
    if (untrack(held)?.id === undefined) setHeld(undefined);
  };
  if (getOwner()) onCleanup(leave);
  return {
    kept: "kept", read: loadKeptTexts, waiting, write, leave,
    open() {
      opened = true;
      const text = own();
      if (text) return hold(text.id, true);
      if (listed === untrack(graphNow)) return take();
      // The texts of this graph are still being read: what is shown meanwhile is what waits.
      setHeld(undefined);
      void loadKeptTexts().then(() => { if (opened && !untrack(held)) take(); });
    },
    notice(say) {
      return createComponent(KeptDraftNotice, {
        get say() { return waiting() && (say?.() ?? (held()?.found ? "draft" : undefined)); },
        drop: () => this.drop(),
      });
    },
    type(text, typed) {
      const was = own();
      if (text === null) return this.drop();
      const id = was?.id ?? newFile();
      opened = true;
      batch(() => {
        keepText(id, { ...was?.place ?? begin(id), ...typed } as KeptPlace, text);
        if (!was) hold(id, false);
        else claim(files.get(id));
      });
    },
    drop() { const text = own(); if (text) void dropText(text.id); },
    sent(saved) { const text = own(); if (text) sentText(text.id, saved); },
  };
}

/** Tests start from an empty app folder. */
export function resetKeptTextsForTests(): void {
  for (const kept of files.values()) clearTimeout(kept.timer);
  files.clear(); told = false; listed = undefined;
  setAll([]); setUnreadable([]);
}
