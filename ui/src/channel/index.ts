// The one place in the window that speaks with the core. The types of the messages are made from the core's. design/18-doors.md
import { Channel, invoke } from "@tauri-apps/api/core";
import type { Answer, FromWindow, LinkTo, News, Offered, OnClipboard, OpenHow, Opening, PdfFile, PrintOutcome, PrintPayload, PrintRequest, PrintStart, Question, Reason, Told, ToWindow } from "./generated/types";

import { each } from "./alone";
import { whenCopied } from "./copies";
export { alone, each } from "./alone";
export { copyText, whenNotCopied } from "./copies";
export { graphs } from "./graphs";
export { mediaRoute, play, type Playing } from "./player";
export type * from "./generated/types";
import { fileUrl } from "./reader";
export { type OfPlugin, pluginFrame, pluginReady, pluginSays, type ToPlugin } from "./plugin";
export { connectReader, fileUrl, readerHost, type ReaderHost } from "./reader";

/** PDF link/outside messages handled directly by the shell so `surface` stays untouched. */
export type PdfNotice =
  | { readonly AskFirstPdf: { readonly address: string; readonly shown: string; readonly how: OpenHow } }
  | { readonly OpenPdf: { readonly file: PdfFile; readonly page: number | null; readonly how: OpenHow } }
  | { readonly OutsidePdf: { readonly path: string; readonly address: string | null } };

/** This is no window of the app but a published site in a browser (`live/tauri.ts`): one reads here, and changes nothing. */
export const isPublished: boolean = document.documentElement.dataset["published"] !== undefined;
/** In a published site: where this place stands among the plain pages. */
export const plainAddress = (): string => `../${location.hash.slice(1) || "index.html"}`;

/** A link to it for other programs; rejects with a sentence that says why there is none. */
export const linkTo = (to: LinkTo): Promise<string> => invoke<string>("link_to", { to });
/** The fonts of this device; `isFixed`: each letter as wide as every other. */
export const installedFonts = (): Promise<readonly (readonly [name: string, isFixed: boolean])[]> => invoke<readonly (readonly [string, boolean])[]>("fonts").catch(() => []);

const isWindows = /Win/.test(navigator.platform);

/** Chromium takes a picture from the page only as a PNG, and then gives it to other programs in the ways they know. */
async function drawnOnClipboard(file: string): Promise<boolean> {
  const picture = new Image();
  picture.crossOrigin = "anonymous";
  picture.src = fileUrl(file);
  await picture.decode();
  const canvas = new OffscreenCanvas(picture.naturalWidth, picture.naturalHeight);
  canvas.getContext("2d")!.drawImage(picture, 0, 0);
  await navigator.clipboard.write([new ClipboardItem({ "image/png": await canvas.convertToBlob() })]);
  return true;
}

export const printData = (ticket: number): Promise<PrintPayload | null> => invoke<PrintPayload | null>("print_data", { ticket });
export const printReady = (ticket: number): Promise<void> => invoke<void>("print_ready", { ticket });
/** The system's window for printing has gone. */
export const printOver = (ticket: number): Promise<void> => invoke<void>("print_over", { ticket });
export const printFailed = (ticket: number, why: string): Promise<void> => invoke<void>("print_failed", { ticket, why });

type Payload<T, K extends string> = T extends Record<K, infer P> ? P : never;
export type DeviceResult = Payload<ToWindow, "DeviceResult">["result"];
export type DeviceDifferences = Payload<DeviceResult, "Differences">;
export type Inspected = Payload<ToWindow, "Inspected">;
export type Inspection = Payload<FromWindow, "Inspect">;
export type Activity = Payload<FromWindow, "Measure">["activity"];

/** What is sent is a name alone, or an object with its name and what it is about. */
export type NamesOf<T> = T extends string ? T : keyof T;
export type Says<T, K> = T extends K ? undefined : T extends { readonly [name in K & string]: infer V } ? V : never;
export const nameIn = <T extends ToWindow | News | Told | Reason>(it: T): NamesOf<T> => (typeof it === "string" ? it : Object.keys(it)[0]) as NamesOf<T>;
/** Who hears what, a row for each: what is missing doesn't compile. */
export type Hears<T, K extends NamesOf<T>> = { readonly [N in K]: (it: Says<T, N>) => void };

/** What comes unasked; answers go to whoever has asked. */
export type Heard = Exclude<
  ToWindow,
  | { Answer: { number: number } }
  | { AnswersStand: number }
  | { File: { file: string } }
  | { AskFirstPdf: { address: string } }
  | { OpenPdf: { file: PdfFile } }
  | { OutsidePdf: { path: string } }
  | { DeviceResult: { ticket: number } }
  | { Inspected: Inspected }
  | { Saved: boolean | null }
  | { Printed: { ticket: number; outcome: PrintOutcome } }
>;

/** The clipboard is empty; holds nothing that can be pasted; or whoever has put something there doesn't answer. */
export type Lacks = "Empty" | "Unusable" | "NoAnswer";

export interface Core {
  readonly opening: Opening;
  measure(activity: Activity, ms?: number): void;
  compare(pasted: string | null, done: (answer: DeviceResult) => void): () => void;
  inspect(action: Inspection): Promise<Inspected>;
  /** Saves reviewed text to a place chosen in the system dialog. null: cancelled; false: failed. */
  saveText(name: string, text: string, save: string, cancel: string): Promise<boolean | null>;
  /** Starts an asynchronous Print or Save as PDF job from one frozen snapshot. */
  printStart(request: PrintRequest): Promise<PrintStart>;
  /** Hears terminal outcomes of Print / Save as PDF jobs started by this window. */
  onPrintOutcome(take: (ticket: number, outcome: PrintOutcome) => void): () => void;
  /** Goes out in this order. Nothing comes back but by the stream; what is lost is asked for again (T2). */
  tell(message: FromWindow): void;
  /** `near` has fallen at this place of our source. From now on what the hand does waits for the page loaded again; answers with the number
   *  of the sign behind all that it did before. */
  fell(at: string): Promise<number>;
  /** All is left for that page (`hasLeft`: or could not be): may it be loaded? False: that, or it has fallen again before anything was done in it, by him or (`isFurther`) of what
   *  was left for it, and he is asked. The app goes on copying `files`. */
  comesAgain(hasLeft: boolean, isFurther: boolean, at: string, files: readonly Bringing[]): Promise<boolean>;
  /**
   * What has come since the last turn is given to `take`, which asks for one after the other until there is none; then the
   * answers go to whoever has asked, all `together`. So a window draws once, however much came while it was busy.
   */
  onMessage(take: (next: () => Heard | undefined) => void, together: (does: () => void) => void): void;
  /** Receives PDF opening and outside-PDF status messages directly from the core. */
  onPdf(take: (message: PdfNotice) => void): () => void;
  /** A file of the graph that is no note, by its way from the graph's folder: `take` gets the address where the web view has it, whole or in
   *  parts, and another one whenever the file has changed; null as long as it isn't there. Until the answer is called: it is not shown any more. */
  file(file: string, take: (address: string | null) => void): () => void;
  /** Puts a file beside the notes, by this name or one like it. The `Attach` that names its number waits for it in the core. */
  bring(file: Incoming): Bringing;
  /** This has no place in the notes. */
  leave(file: Incoming): void;
  /** What the system's clipboard has for whoever pastes now; `selected`: with the middle button. Nothing, if it can't be reached. */
  clipboard(selected: boolean): Promise<string>;
  /** Why a paste has brought nothing. */
  clipboardLacks(): Promise<Lacks>;
  /** Puts a picture of the graph onto the clipboard, by its way from the graph's folder. False: that can't be done. */
  copyPicture(file: string): Promise<boolean>;
  /** What was cut before Tine was closed, for a paste while the clipboard is empty. */
  lastCut(): Promise<string | null>;
  /** The same with all that it has, where the web view keeps files and pictures, and the words beside them, from its page. null: not here. */
  onClipboard(): Promise<OnClipboard | null>;
  /** The page is asked what to copy, or is given a paste, as if the key was pressed. */
  asks(what: "Copy" | "Paste" | "PasteAsPlainText"): Promise<void>;
  /** This window gets the size that holds on this device now. */
  applySize(): Promise<void>;
  /** `take` gets the answer, first rows first (`whole`), and again after each change, until `end`. `null`: Tine broke down over it. */
  ask(question: Question, most: number, take: (answer: Answer | null) => void): Asking;
  /** `take` is called once, when whoever has asked has been given an answer that knows of all that this window knows by now. */
  answersStand(take: () => void): void;
}

/** A file from elsewhere: the page has it, or only its name, and the app the rest. */
export type Incoming = File | Offered;

export interface Bringing {
  readonly number: number;
  /** The app copies it by itself, and goes on without this page. */
  readonly offered: number | null;
  /** It stands there whole, with its path from the graph's folder. Else it fails with the reason, a sentence of the system or nothing. */
  readonly end: Promise<string | undefined>;
  /** Nobody wants it any more: it fails at once, and nothing of it stays. */
  stop(): void;
}

export interface Asking {
  /** Another number of rows of the same answer. */
  most(most: number): void;
  /** Another question in the place of this one, which is over: `take` hears the answers to that one alone. What was found for this one is used for it if it can be. */
  instead(question: Question, take: (answer: Answer | null) => void): Asking;
  /** It is not shown any more. A question that has changed is a new one: end this, ask that (`instead`, if they have much in common). */
  end(): void;
}

/** In bytes; so much of a file that is brought is in the memory. */
const PIECE = 1 << 20;

/** So long, in ms, a turn goes on taking in; then what it took is drawn, and a key that was pressed has its turn. */
const TURN = 50;
/** One that took longer, drawing and all, is followed by a frame, and the answers are left to the next: else what was typed
 *  meanwhile stands in the page and is not seen. */
const LONG = 10;
/** No frame comes in a window that nobody sees. */
const NO_FRAME = 100;
/** For good: WebKit never gives a channel back. */
const { port1: turns, port2: turn } = new MessageChannel();

export async function connect(): Promise<Core> {
  const come: Heard[] = [];
  /** By the number of the question: of several answers to one only the last counts. */
  const answers = new Map<number, Answer | null>();
  let taker: { readonly take: (next: () => Heard | undefined) => void; readonly together: (does: () => void) => void } | null = null;
  const asked = new Map<number, (answer: Answer | null) => void>();
  let numbers = 0;
  const files = new Map<string, { readonly takers: Set<(address: string | null) => void>; address?: string | null }>();
  const pdfListeners = new Set<(message: PdfNotice) => void>();
  const pdfQueued: PdfNotice[] = [];
  /** It has just worked: what has come meanwhile, and comes before this is over, goes together into the next turn. */
  let isBehind = false;
  const takeATurn = (): void => {
    if (isBehind || !taker || !(come.length || answers.size)) return;
    const begin = performance.now();
    const end = begin + TURN;
    const isOver = (): boolean => performance.now() > end;
    const isLong = (): boolean => performance.now() - begin >= LONG;
    isBehind = true;
    try {
      if (come.length) taker.take(() => (isOver() ? undefined : come.shift()));
      if (answers.size && !come.length && !isLong())
        taker.together(() => {
          for (const [number, answer] of answers) {
            answers.delete(number);
            asked.get(number)?.(answer);
            if (isOver()) break;
          }
        });
    } finally {
      // it comes behind all that waits by now; a thing that comes alone doesn't wait for it
      if (!isLong() || document.hidden) turn.postMessage(null);
      else {
        let isAsked = false;
        const next = (): void => {
          if (!isAsked) turn.postMessage(null);
          isAsked = true;
        };
        requestAnimationFrame(next);
        setTimeout(next, NO_FRAME);
      }
    }
  };
  turns.onmessage = () => {
    isBehind = false;
    takeATurn();
  };
  let comparison: { ticket: number; done: (answer: DeviceResult) => void } | undefined;
  let inspection: ((result: Inspected) => void) | undefined;
  let saved: ((result: boolean | null) => void) | undefined;
  const printListeners = new Set<(ticket: number, outcome: PrintOutcome) => void>();
  const stream = new Channel<ToWindow>((m) => {
    if (typeof m === "object" && "DeviceResult" in m) {
      if (comparison?.ticket === m.DeviceResult.ticket) {
        const { done } = comparison;
        comparison = undefined;
        done(m.DeviceResult.result);
      }
      return;
    }
    if (typeof m === "object" && "Inspected" in m) {
      inspection?.(m.Inspected);
      inspection = undefined;
      return;
    }
    if (typeof m === "object" && "Saved" in m) {
      saved?.(m.Saved);
      saved = undefined;
      return;
    }
    if (typeof m === "object" && "Printed" in m) {
      const { ticket, outcome } = m.Printed;
      each(printListeners, (take) => take(ticket, outcome));
      return;
    }
    if (typeof m === "object" && "File" in m) {
      const { file, version } = m.File;
      const shown = files.get(file);
      if (!shown) return;
      const address = (shown.address = !version?.startsWith("data:") ? version === null ? null : fileUrl(`${file}?${version}`) : version);
      each(shown.takers, (take) => take(address));
      return;
    }
    if (typeof m === "object" && ("AskFirstPdf" in m || "OpenPdf" in m || "OutsidePdf" in m)) {
      if (pdfListeners.size) each(pdfListeners, (take) => take(m));
      else pdfQueued.push(m);
      return;
    }
    if (typeof m === "object" && "AnswersStand" in m) answers.set(m.AnswersStand, null); // in its turn, behind the answers
    else if (typeof m === "object" && "Answer" in m) answers.set(m.Answer.number, m.Answer.answer);
    else come.push(m);
    takeATurn();
  });
  const opening = await invoke<Opening>("opened", { stream });
  numbers = opening.hello.sender.count * 2 ** 32; // files that the page before this one brought here may still be on their way

  // one at a time, as two calls under way could overtake each other; what is said meanwhile goes together
  let waiting: FromWindow[] = [];
  let underWay = false;
  let after: (() => void)[] = [];
  const send = async (): Promise<void> => {
    underWay = true;
    await undefined; // what is told in one go is one call: what is no longer asked, and what is asked instead
    while (waiting.length || after.length) {
      const [messages, then] = [waiting, after];
      [waiting, after] = [[], []];
      if (messages.length) await invoke("said", { messages }).catch(() => undefined);
      for (const go of then) go();
    }
    underWay = false;
  };
  const tell = (message: FromWindow): void => {
    waiting.push(message);
    if (!underWay) void send();
  };
  const measure = (activity: Activity, ms?: number): void => tell({ Measure: { activity, ms: ms === undefined ? null : Math.min(0xffffffff, Math.max(0, Math.round(ms))) } });
  whenCopied(() => tell("Copied"));
  /** The core has all that was said until now: a file is called by the setting that was changed just before. */
  const isSaid = (): Promise<void> => (underWay ? new Promise((go) => after.push(go)) : Promise.resolve());
  // one after the other: the core takes in one at a time, and the pieces of others would only wait there
  let before: Promise<void> = Promise.resolve();
  const bring = async (file: Incoming, number: number, isOver: () => boolean): Promise<string | undefined> => {
    if (!(file instanceof Blob)) return isOver() ? undefined : await invoke<string>("take", { offered: file.number, number });
    try {
      for (let at = 0; ; at += PIECE) {
        if (isOver()) throw ""; // only here, between two pieces: the next would begin the file anew
        const isLast = at + PIECE >= file.size;
        const headers = { "tine-number": `${number}`, ...(at ? {} : { "tine-name": encodeURIComponent(file.name) }), ...(isLast ? { "tine-last": "1" } : {}) };
        const way = await invoke<string | null>("bring", await file.slice(at, at + PIECE).arrayBuffer(), { headers });
        if (way !== null) return way;
      }
    } catch (why) {
      tell({ BringsNoMore: number });
      throw why;
    }
  };
  const ask = (question: Question, first: number, take: (answer: Answer | null) => void, insteadOf: number | null): Asking => {
    const number = ++numbers;
    let rows = first;
    // Only the first answer belongs to this request. A later one can be hours away.
    const started = performance.now();
    const kind = typeof question === "string" ? null : "Words" in question || "Names" in question ? "Search" : "Query" in question ? "Query" : "LinksTo" in question ? "References" : null;
    asked.set(number, (answer) => {
      asked.set(number, take);
      if (!answer) measure("AnswerFailed");
      else if (kind) measure(kind, performance.now() - started);
      take(answer);
    });
    tell({ Ask: { number, question, most: rows, instead_of: insteadOf } });
    return {
      most(most) {
        tell({ Ask: { number, question, most: (rows = most), instead_of: null } });
      },
      instead(next, take) {
        asked.delete(number);
        return ask(next, rows, take, number);
      },
      end() {
        if (asked.delete(number)) tell({ AskedNoMore: number });
      },
    };
  };
  return {
    opening,
    tell,
    measure,
    compare: (pasted, done) => {
      const ticket = ++numbers;
      comparison = { ticket, done };
      tell({ Compare: { ticket, pasted } });
      return () => {
        if (comparison?.ticket === ticket) {
          comparison = undefined;
          tell("StopComparing");
        }
      };
    },
    inspect: (action) => new Promise((resolve) => {
      if (inspection) return resolve(null);
      inspection = resolve;
      tell({ Inspect: action });
    }),
    saveText: (name, text, save, cancel) => new Promise((resolve) => {
      if (saved) return resolve(null);
      saved = resolve;
      tell({ SaveText: { name, text, save, cancel } });
    }),
    printStart: async (request) => {
      await isSaid();
      return invoke<PrintStart>("print_start", { request });
    },
    onPrintOutcome(take) {
      printListeners.add(take);
      return () => void printListeners.delete(take);
    },
    ask: (question, most, take) => ask(question, most, take, null),
    answersStand(take) {
      const number = ++numbers;
      asked.set(number, () => {
        asked.delete(number);
        take();
      });
      tell({ DoAnswersStand: number });
    },
    fell: async (at) => {
      await isSaid();
      return invoke<number>("fell", { at });
    },
    comesAgain: (hasLeft, isFurther, at, files) => invoke<boolean>("comes_again", { hasLeft, isFurther, at, files: files.map(({ offered, number }) => [offered, number]) }),
    clipboard: async (selected) => {
      // Chromium gives the system what was copied from another process, and later. This question goes the same way behind it.
      if (isWindows) await navigator.clipboard.readText().catch(() => "");
      return invoke<string>("clipboard", { selected }).catch(() => "");
    },
    clipboardLacks: () => invoke<Lacks>("clipboard_lacks").catch((): Lacks => "NoAnswer"),
    copyPicture: (file) => (isWindows ? drawnOnClipboard(file) : invoke<boolean>("copy_picture", { file })).catch(() => false),
    lastCut: () => invoke<string | null>("last_cut").catch(() => null),
    onClipboard: () => invoke<OnClipboard | null>("on_clipboard").catch(() => null),
    asks: (what) => invoke<void>("asks", { what }),
    applySize: () => invoke<void>("apply_size").catch(() => undefined),
    onMessage(take, together) {
      taker = { take, together };
      isBehind = true; // whoever takes isn't whole yet: what has come already waits until all of the window is made
      turn.postMessage(null);
    },
    onPdf(take) {
      pdfListeners.add(take);
      while (pdfQueued.length) take(pdfQueued.shift()!);
      return () => void pdfListeners.delete(take);
    },
    file(file, take) {
      const own = (address: string | null): void => take(address); // the same one may be given twice
      let shown = files.get(file);
      if (!shown) {
        files.set(file, (shown = { takers: new Set() }));
        tell({ FileShown: file });
      }
      shown.takers.add(own);
      if (shown.address !== undefined) own(shown.address);
      return () => {
        const { takers } = shown;
        if (!takers.delete(own) || takers.size) return;
        files.delete(file);
        tell({ FileShownNoMore: file });
      };
    },
    leave(file) {
      if (!(file instanceof Blob)) tell({ LeavesOffered: file.number });
    },
    bring(file) {
      const number = ++numbers;
      let isOver = false;
      let stop = (): void => undefined;
      const stopped = new Promise<never>((_, fails) => (stop = () => fails("")));
      // the wish that names it is said before it, in this same moment
      const isBrought = Promise.all([before, Promise.resolve().then(isSaid)]).then(() => bring(file, number, () => isOver));
      const end = Promise.race([isBrought, stopped]);
      before = (file instanceof Blob ? isBrought : end).then(() => undefined, () => undefined);
      return {
        number,
        offered: file instanceof Blob ? null : file.number,
        end,
        stop() {
          isOver = true;
          tell({ BringsNoMore: number });
          stop();
        },
      };
    },
  };
}

/** The page could not be made. */
export const notBegun = (why: string): Promise<void> => invoke("not_begun", { why });
