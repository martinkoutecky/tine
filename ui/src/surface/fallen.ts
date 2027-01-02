// `near` can fall, by a fault of ours or of the browser. It can't be asked again then, so the page is loaded anew, as after its death,
// and what is still to come into the text is handed over to it, as things that wait (W6). design/16-surface.md, W16
import type { KeptPlace, Later } from "./later";
import { pageIn, pageOf } from "./later";
import { oneMoreTurn, type Turn, type WaitingKey, wordsOf } from "./glass";
import type { Caret, Incoming, PageId, Stamped } from "../channel";
import { Window as Near } from "./near/near.js";

/** `near` is no more: nothing has come of what it was asked. */
export class Fallen extends Error {}

/** What falls so often is not done once more, but its words are offered back. */
const ENOUGH = 2;

type Does = (...given: never[]) => ReturnType<Near[keyof Near]>;
export type Fault = Error | string | null;

/** From the first time that anything goes wrong in `near` on, or when the answer is called, it is never entered again. `falls` hears where
 *  it was. */
export function guard(near: Near, falls: (at: string) => void): () => void {
  let hasFallen = false;
  for (const name of Object.getOwnPropertyNames(Near.prototype)) {
    const { value: does }: { value?: Does } = Object.getOwnPropertyDescriptor(Near.prototype, name)!;
    if (!does || /^(constructor|free$|_)/.test(name)) continue;
    const value: Does = (...given) => {
      if (hasFallen) throw new Fallen();
      try {
        return does.apply(near, given);
      } catch (why) {
        hasFallen = true;
        falls(placeOf(why as Fault));
        throw new Fallen();
      }
    };
    Object.defineProperty(near, name, { value });
  }
  return () => void (hasFallen = true);
}

/** It may also fall over a name or the like, outside of `Near`, where nobody stands around it. */
export function hearFalls(falls: (at: string) => void): void {
  const hears = (why: Fault): void => {
    if (why instanceof WebAssembly.RuntimeError) falls(placeOf(why));
  };
  window.addEventListener("error", ({ error }: { readonly error: Fault }) => hears(error));
  window.addEventListener("unhandledrejection", ({ reason }: { readonly reason: Fault }) => hears(reason));
}

/** The place in our source, or in what was made of it; never what was said of it, as that may hold his words. */
function placeOf(why: Fault): string {
  const { nearFell } = globalThis as { nearFell?: string };
  return nearFell ?? /wasm-function.[\w$:.<>]*.?/.exec((why instanceof Error && why.stack) || "")?.[0] ?? "";
}

type Key = Pick<KeyboardEventInit, "key" | "code" | "ctrlKey" | "shiftKey" | "altKey" | "metaKey" | "modifierAltGraph">;
interface Passed {
  readonly what: string | { readonly key: Key } | { readonly later: Later };
  /** So often has it fallen when its turn had come. */
  readonly fell: number;
}
/** Only this page has what is in it. */
const isOfPage = (files: readonly Incoming[] | undefined): boolean => files?.some((file) => file instanceof Blob) ?? false;
/** What waits in a column, and for where. */
export interface Left {
  /** null: for the pages on their way, or nothing was there. */
  readonly place: KeptPlace | null;
  readonly page: PageId | null;
  /** The same by a number, for when the letter in front of the cursor never came to the core. */
  readonly stood: Omit<Caret, "section"> | null;
  /** The keys went to this column. */
  readonly isFront: boolean;
  readonly waiting: readonly Turn[];
}
interface Written extends Omit<Left, "waiting"> {
  readonly waiting: readonly Passed[];
}
interface Kept {
  /** All that was still to be done is in it. Else its page died, and only where the cursor was is known. */
  readonly isWhole: boolean;
  readonly left: readonly Written[];
  /** The keys went to this field, and to no column. */
  readonly field: FieldLeft | null;
  readonly lost: readonly string[];
}
/** A field in which he writes: what it is for, and what stands in it. */
export interface FieldLeft {
  readonly label: string;
  readonly words: string;
}

/** A section has another number in the page loaded again; none has this one. */
const NONE = 0;

/** null: it means nothing any more, or only this page has it. No letter of his is in one of those. */
function passed({ what, fell = 0 }: Turn): Passed | null {
  if (typeof what === "string") return { what, fell };
  if (what instanceof KeyboardEvent) {
    const { key, code, ctrlKey, shiftKey, altKey, metaKey } = what;
    return { what: { key: { key, code, ctrlKey, shiftKey, altKey, metaKey, modifierAltGraph: what.getModifierState("AltGraph") } }, fell };
  }
  if ("goes" in what) return { what: { later: { goes: { ...what.goes, section: NONE } } }, fell };
  if ("wish" in what) return { what: { later: { ...what, section: NONE } }, fell };
  if ("files" in what) return isOfPage(what.files) ? null : { what: { later: { ...what, to: what.to && { ...what.to, section: NONE } } }, fell };
  if ("puts" in what && isOfPage(what.puts.files)) return null;
  return "writes" in what || "puts" in what || "paste" in what || pageIn(what) !== null ? { what: { later: what }, fell } : null;
}
function waits({ what }: Passed): WaitingKey {
  if (typeof what === "string") return what;
  return "key" in what ? new KeyboardEvent("keydown", what.key) : what.later;
}

const KEPT = "left-before";
const read: (kept: string) => Kept = JSON.parse;

/** `lost`: the names of files that he is to add again. */
export function leave(all: readonly Left[], lost: readonly string[]): void {
  const left = all.map((one): Written => ({ ...one, place: one.place && { ...one.place, section: NONE }, waiting: one.waiting.flatMap((turn) => passed(turn) ?? []) }));
  const files = all.flatMap((one) => one.waiting).flatMap(({ what }) => (typeof what !== "object" ? [] : "files" in what ? what.files : "puts" in what ? (what.puts.files ?? []) : []));
  const kept: Kept = { isWhole: true, left, field, lost: [...lost, ...files.filter((file) => file instanceof Blob).map((file) => file.name)] };
  sessionStorage.setItem(KEPT, JSON.stringify(kept));
}

let stood = "";
let cursor: readonly Left[] = [];
let field: FieldLeft | null = null;
function stands(): void {
  const now = JSON.stringify({ isWhole: false, left: cursor, field, lost: [] });
  if (now !== stood) sessionStorage.setItem(KEPT, (stood = now));
}
/** The process of a page can die at any time, and the keys of that moment are held for the next one (18, N13): the cursor is to be where it was. */
export function standsAt(place: Stamped | null, caret: Caret | null): void {
  cursor = place && caret ? [{ place: { ...place, section: NONE }, page: pageOf(place), stood: { block: caret.block, at: caret.at }, isFront: true, waiting: [] }] : [];
  stands();
}
/** And with the keys it is the same: as long as he writes in a field they are for no block (17, H13). null: he has left it. */
export function writesIn(now: FieldLeft | null): void {
  field = now;
  stands();
}

/** The words of it, for him. */
export const wordsLeft = (all: readonly WaitingKey[]): string =>
  wordsOf(all.map((what) => (typeof what === "object" && "wish" in what && "Paste" in what.wish ? what.wish.Paste.text : what)));

/** What the page before has left, once. null: it has not fallen. `again`: what would only fall again. */
export function found(): { readonly left: readonly Left[]; readonly field: FieldLeft | null; readonly again: string; readonly lost: readonly string[]; readonly isWhole: boolean } | null {
  const kept = sessionStorage.getItem(KEPT);
  if (kept === null) return null;
  sessionStorage.removeItem(KEPT);
  const { left: written, field, lost, isWhole } = read(kept);
  const again = written.flatMap((left) => left.waiting.filter((one) => one.fell >= ENOUGH).map(waits));
  const left = written.map((one) => ({ ...one, waiting: one.waiting.filter((w) => w.fell < ENOUGH).map((w) => ({ n: oneMoreTurn(), what: waits(w), fell: w.fell })) }));
  return { left, field, again: wordsLeft(again), lost, isWhole: isWhole && !again.length && !lost.length };
}
