// Manages isolated PDF reader child webviews for this notes window (17, H11; design/24-pdf.md).
// Tracks visible reader rectangles for `room()`, hides those under anything that lies over the window (`isUnder`),
// routes `FromReader` events, and mediates outside-PDF approvals.
// Keeps NO focus flag: the app (`app/src/views.rs`, `app/src/hand.rs`) is the single owner of keyboard focus.
import { createSignal } from "solid-js";
import { each, isPublished, readerHost, type FromReader, type PdfFile, type ReaderBounds, type ReaderCommand, type ReaderEvent } from "../channel";
import { type Column, holdsHand } from "../surface";
import type { Frame, Side } from "./frame";
import { type Box, excludeFromRoom, isUnder, type Layer } from "./parts";

export interface RegisteredReader {
  readonly id: string;
  readonly file: PdfFile;
  readonly isOf: (column: Column) => boolean;
  readonly host: () => HTMLElement | undefined;
  readonly kept: () => string | null;
  readonly onFocused: () => void;
  readonly onLeave: (backward: boolean) => void;
  readonly onMessage: (message: FromReader) => void;
  readonly onDied: () => void;
}

interface Entry extends RegisteredReader {
  bounds: Box | null;
  wantVisible: boolean;
  shown: boolean;
  hiddenByOverlay: boolean;
  /** One for each command that it has been told and has not done. */
  readonly does: (() => void)[];
}

let seq = 0;
let turn = 0;
let started = false;
let hostFrame: Frame | null = null;
let presses: (key: string) => void;
let currentOver: Side | null = null;
let currentLayers: readonly Layer[] = [];

const entries = new Map<string, Entry>();
const outsideWatchers = new Map<string, Set<(address: string | null) => void>>();
const [boxes, setBoxes] = createSignal<readonly Box[]>([]);

export function pdfKey(file: PdfFile): string {
  return "Graph" in file ? `g:${file.Graph}` : `o:${file.Outside}`;
}

export function isSamePdf(a: PdfFile, b: PdfFile): boolean {
  return pdfKey(a) === pdfKey(b);
}

export function pdfTitle(file: PdfFile): string {
  const path = "Graph" in file ? file.Graph : file.Outside;
  const slash = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return slash >= 0 ? path.slice(slash + 1) : path;
}

export function nextReaderId(): string {
  return `pdf-${++seq}-${Math.floor(Math.random() * 1e6)}`;
}

/** `press`: a key, as if pressed where the user is. */
export function initPdfHost(frame: Frame, press: (key: string) => void): void {
  hostFrame = frame;
  presses = press;
  if (started || isPublished) return; // there a browser shows them
  started = true;
  excludeFromRoom(boxes);
  window.addEventListener("reader-focus", (e) => {
    const id = (e as CustomEvent<string>).detail;
    entries.get(id)?.onFocused();
  });
  window.addEventListener("focus", () => void readerHost.pageHasKeyboard());
  // A command typed in a reader has brought the keyboard here (`app/src/hand.rs`). If it has led him nowhere else, he is still there.
  const looks = (): void => {
    const reader = [...entries.values()].find((e) => e.shown && e.host() === document.activeElement);
    if (!reader) return;
    const before = turn;
    const goesBack = (done: () => void): void => {
      if (turn === before && reader.host() === document.activeElement && !hasActiveOverlay()) focusReader(reader.id);
      done();
    };
    holdsHand(new Promise<void>((done) => setTimeout(goesBack, 0, done))); // when all have heard the key
  };
  window.addEventListener("keydown", looks, true);
  void readerHost.onEvent(handleReaderEvent);
}

function handleReaderEvent(event: ReaderEvent): void {
  if ("Died" in event) {
    const entry = entries.get(event.Died.id);
    if (entry) {
      unregisterReader(entry.id);
      entry.onDied();
    }
    return;
  }
  const { id, message } = event.From;
  const entry = entries.get(id);
  if (!entry) return;
  if (message === "Did") return entry.does.shift()?.();
  if (message === "Focused") return entry.onFocused();
  if (message === "SecondView") {
    hostFrame?.openSecondPdfView(entry.file, entry.kept());
    return;
  }
  if (message === "OpenElsewhere") {
    hostFrame?.core.tell({ PdfElsewhere: entry.file });
    return;
  }
  if (typeof message === "object" && "Undo" in message) return presses(message.Undo.again ? "mod+shift+z" : "mod+z");
  if (typeof message === "object" && "SetTone" in message) {
    hostFrame?.setDevice({ PdfTone: message.SetTone });
    return;
  }
  if (typeof message === "object" && "OpenExternal" in message) {
    hostFrame?.openAddress(message.OpenExternal.address, false, "Here", true);
    return;
  }
  if (typeof message === "object" && "Leave" in message) {
    entry.onLeave(message.Leave.backward);
    return;
  }
  entry.onMessage(message);
}

function applyVisibility(entry: Entry): void {
  entry.hiddenByOverlay = isUnder(entry.bounds);
  const nextShown = entry.wantVisible && !entry.hiddenByOverlay;
  if (nextShown === entry.shown) return;
  entry.shown = nextShown;
  void readerHost.visible(entry.id, nextShown).catch(() => undefined);
}

function publishBoxes(): void {
  const list: Box[] = [];
  for (const entry of entries.values()) {
    if (entry.wantVisible && entry.bounds) list.push(entry.bounds);
  }
  setBoxes(list);
}

export function hasActiveOverlay(): boolean {
  return currentOver !== null || currentLayers.length > 0;
}

export function syncOverlays(over: Side | null, openLayers: readonly Layer[]): void {
  const wasOpen = currentOver !== null || currentLayers.length > 0;
  const isOpen = over !== null || openLayers.length > 0;
  currentOver = over;
  currentLayers = openLayers;
  isUnder(null); // asked again when a box comes, though there is no reader yet
  if (isOpen && entries.size > 0) focusNotes();
  for (const entry of entries.values()) applyVisibility(entry);
  if (wasOpen && !isOpen) {
    for (const entry of entries.values()) {
      if (entry.shown && entry.host() === document.activeElement) {
        focusReader(entry.id);
        break;
      }
    }
  }
}

export function registerReader(reader: RegisteredReader, initialBounds: ReaderBounds): void {
  const box: Box = {
    left: initialBounds.x,
    top: initialBounds.y,
    right: initialBounds.x + initialBounds.width,
    bottom: initialBounds.y + initialBounds.height,
  };
  const entry: Entry = {
    ...reader,
    bounds: box,
    wantVisible: initialBounds.width >= 10 && initialBounds.height >= 10,
    shown: true,
    hiddenByOverlay: false,
    does: [],
  };
  entries.set(reader.id, entry);
  publishBoxes();
  applyVisibility(entry);
}

export function updateReaderBounds(id: string, bounds: ReaderBounds | null): void {
  const entry = entries.get(id);
  if (!entry) return;
  if (!bounds || bounds.width < 10 || bounds.height < 10) {
    entry.bounds = null;
    entry.wantVisible = false;
  } else {
    entry.bounds = {
      left: bounds.x,
      top: bounds.y,
      right: bounds.x + bounds.width,
      bottom: bounds.y + bounds.height,
    };
    entry.wantVisible = true;
    void readerHost.place(id, bounds).catch(() => undefined);
  }
  publishBoxes();
  applyVisibility(entry);
}

export function unregisterReader(id: string): void {
  const entry = entries.get(id);
  if (!entry) return;
  entries.delete(id);
  for (const done of entry.does.splice(0)) done(); // it will not say it any more
  publishBoxes();
}

export function focusReader(id: string): void {
  if (!entries.has(id)) return;
  holdsHand(readerHost.focus(id, ++turn));
}

/** What he types behind the key that did this belongs where it leads, as into the field of Find: so the keys wait for it. */
export function tellReader(id: string, command: ReaderCommand): void {
  const entry = entries.get(id);
  if (!entry) return;
  if (entry.host() === document.activeElement) focusReader(id); // first the keyboard, as that alone may lead elsewhere in it
  holdsHand(new Promise<void>((done) => entry.does.push(done)));
  void readerHost.send(id, { Command: command }).catch(() => entry.does.shift()?.());
}

export function focusNotes(): void {
  if (!entries.size) return;
  holdsHand(readerHost.focus(null, ++turn));
}

export function hearOutsidePdf(path: string, address: string | null): void {
  const set = outsideWatchers.get(path);
  if (!set) return;
  each(set, (take) => take(address));
}

export function watchOutsidePdf(path: string, take: (address: string | null) => void): () => void {
  let set = outsideWatchers.get(path);
  if (!set) outsideWatchers.set(path, (set = new Set()));
  set.add(take);
  return () => {
    set.delete(take);
    if (!set.size) outsideWatchers.delete(path);
  };
}

function entryFor(column: Column): Entry | null {
  for (const entry of entries.values()) {
    if (entry.wantVisible && entry.isOf(column)) return entry;
  }
  return null;
}

export function sendToPdf(column: Column, command: ReaderCommand): boolean {
  const entry = entryFor(column);
  if (!entry) return false;
  if (command === "Find") focusReader(entry.id);
  tellReader(entry.id, command);
  return true;
}

export function pdfInfoFor(column: Column): { readonly file: PdfFile; readonly kept: string | null } | null {
  const entry = entryFor(column);
  if (!entry) return null;
  return { file: entry.file, kept: entry.kept() };
}
