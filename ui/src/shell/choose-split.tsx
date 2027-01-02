// Where a new split would come, seen before it is there (chapter 10): while a tab is dragged, and while one chooses with the
// arrows among the splits, the borders between them and their edges, to which Escape leads that has nothing else to do.
import { createMemo, createSignal, type JSX, Show as When } from "solid-js";
import type { Split } from "../channel";
import { say } from "../speech";
import { isHeld, isLetter, nameOf } from "../surface";
import { type Box, drawn, type Line, type Place, roomAt, type Way, WHOLE } from "./areas";
import type { Do } from "./do";
import { landing } from "./drag";
import { type Frame, placeIn } from "./frame";
import { nameOfShow } from "./names";
import { boxOf, open } from "./parts";
import { openSearch } from "./search";
import { openTabs } from "./tabs";
import "./choose-split.css";

/** A split, a border by its number, or a place where there is none yet; `of`: the split from which one came there. */
type Spot = { readonly split: number } | { readonly line: number; readonly of: number } | { readonly place: Place; readonly side: Way; readonly of: number };
const [spot, setSpot] = createSignal<Spot | null>(null);

const back: Readonly<Record<Way, Way>> = { left: "right", right: "left", up: "down", down: "up" };
const isFlat = (side: Way): boolean => side === "up" || side === "down";
/** Shares are added up: what should be the same may differ in the last digits. */
const isAt = (a: number, b: number): boolean => Math.abs(a - b) < 1e-6;
/** What stands at this side of the window or of a split. */
const edgeOf = ({ left, top, width, height }: Box, side: Way): number => ({ left, up: top, right: left + width, down: top + height })[side];
/** Seen from this side, it lies over the middle of the other. */
function faces(box: Box, middle: Box, side: Way): boolean {
  const [from, length, at] = isFlat(side) ? [box.left, box.width, middle.left + middle.width / 2] : [box.top, box.height, middle.top + middle.height / 2];
  return from <= at + 1e-6 && at < from + length - 1e-6;
}

/** One further that way; null: there is nothing. */
function beyond(frame: Frame, now: Spot, side: Way): Spot | null {
  const { areas } = frame.now;
  const { splits, lines } = drawn(areas);
  if ("split" in now) {
    const [of, own] = [now.split, splits[now.split]!];
    const line = lines.findIndex((l) => l.flat === isFlat(side) && isAt(edgeOf(l.box, side), edgeOf(own, side)) && faces(l.box, own, side));
    return line < 0 ? { place: { beside: of, side }, side, of } : { line, of };
  }
  const own = splits[now.of]!;
  if ("line" in now) {
    const { flat, box } = lines[now.line]!;
    if (flat !== isFlat(side)) return null;
    const isBehind = isAt(edgeOf(own, side), edgeOf(box, side));
    if (!isBehind) return { split: now.of };
    const to = splits.findIndex((b) => isAt(edgeOf(b, back[side]), edgeOf(box, side)) && faces(b, own, side));
    return to < 0 ? null : { split: to };
  }
  if (side === back[now.side]) return "along" in now.place ? { ...now, place: { beside: now.of, side: now.side } } : { split: now.of };
  // from the edge of the split to that of the window, if that is another
  const along: Place = { along: side };
  const isOther = side === now.side && JSON.stringify(roomAt(areas, along)) !== JSON.stringify(roomAt(areas, now.place));
  return isOther ? { ...now, place: along } : null;
}

const placeOf = (frame: Frame, at: Spot): Place | null => ("split" in at ? null : "place" in at ? at.place : { between: drawn(frame.now.areas).lines[at.line]! });
const nameOfSplit = (split: Split): string => nameOfShow(placeIn(split).show);

/** With several in a narrow window, the list of their tabs. */
export function chooseSplit(all: Do): void {
  const { frame } = all;
  const { splits, here } = frame.now;
  if (frame.narrow()) return splits.length > 1 ? openTabs(frame) : undefined;
  frame.setChooses(true);
  setSpot({ split: here });
  const main = boxOf(document.querySelector("main")!);
  const at = { left: main.left + 16, right: main.right, top: main.bottom - 8, bottom: main.bottom - 8 };
  const close = open({
    kind: "small",
    givesWay: true,
    label: say("split.choose"),
    at,
    view: () => <Choosing all={all} close={() => close()} />,
    closed() {
      setSpot(null);
      frame.setChooses(false);
    },
  });
}

function Choosing({ all, close }: { readonly all: Do; readonly close: () => void }): JSX.Element {
  const { frame } = all;
  const words = (): string => {
    const at = spot();
    if (!at) return "";
    const { splits } = frame.now;
    if ("split" in at) return say("split.isSplit", { n: at.split + 1, all: splits.length, page: nameOfSplit(splits[at.split]!) });
    if ("line" in at) return say("split.isBorder", { page: nameOfSplit(splits[at.of]!) });
    return "along" in at.place ? say(`split.along.${at.side}`) : say(`split.edge.${at.side}`, { page: nameOfSplit(splits[at.of]!) });
  };
  const hint = (): string => {
    const at = spot();
    return at && "split" in at ? say(frame.now.splits.length > 1 ? "split.hint" : "split.hintAlone") : say(at && "line" in at ? "split.hintBorder" : "split.hintEdge");
  };

  const onSplit = (at: number, name: string): boolean => {
    const { split: from, tab } = frameHere();
    const split = frame.now.splits[at]!;
    if (name === "enter") return done(() => frame.goInto(split));
    if (name === "shift+enter") return done(() => (split === from ? frame.goInto(split) : frame.moveTab(from, from.tabs.indexOf(tab), split, split.tabs.length)));
    if (name === "space") return done(() => frame.fillWindow(split));
    if (name === "delete" || name === "backspace") return done(() => frame.closeSplit(split));
    return false;
  };
  const onPlace = (place: Place, name: string, e: KeyboardEvent): boolean => {
    const { split, tab } = frameHere();
    if (name === "enter") return done(() => frame.divide(split, place));
    if (name === "shift+enter") return done(() => frame.carryTab({ split, tab }, place));
    if (!isLetter(e) || name === "space") return false;
    return done(() => openSearch(all, all.here(), "names", e.key, place));
  };
  const frameHere = (): { readonly split: Split; readonly tab: Split["tabs"][number] } => all.here().tab;
  /** The box goes first, and the keys are where they were: from there it is done. */
  const done = (does: () => void): true => {
    close();
    all.here().column.cursorAgain(); // Escape had led here, away from it
    does();
    return true;
  };
  const moves = (line: Line, name: string): boolean => {
    const by = ({ "shift+left": -STEP, "shift+up": -STEP, "shift+right": STEP, "shift+down": STEP })[name];
    if (by === undefined || line.flat !== /up|down/.test(name)) return false;
    frame.moveLine(line, (line.flat ? line.box.top : line.box.left) + by);
    return true;
  };
  const key = (e: KeyboardEvent): void => {
    const [at, name] = [spot(), nameOf(e)];
    if (!at) return;
    if (name === "left" || name === "right" || name === "up" || name === "down") setSpot(beyond(frame, at, name) ?? at);
    else if (!("split" in at ? onSplit(at.split, name) : ("line" in at && moves(drawn(frame.now.areas).lines[at.line]!, name)) || onPlace(placeOf(frame, at)!, name, e))) {
      // it is none of ours, so it means what it means without the box, but where a letter would begin a name
      if ("split" in at && !isHeld(e)) close();
      return;
    }
    e.preventDefault();
  };
  return (
    <div class="which-split" tabindex={0} onKeyDown={key}>
      <p aria-live="polite">{words()}</p>
      <p class="hint">{hint()}</p>
    </div>
  );
}
/** So far a border goes with one key, of the whole. */
const STEP = 0.02;

/** Lies over the splits, where the new one would come, or on the one that is chosen. */
export function Shade(props: { readonly frame: Frame }): JSX.Element {
  const { frame } = props;
  const box = createMemo((): { readonly box: Box; readonly isNew: boolean } | null => {
    const [to, at] = [landing(), spot()];
    const { areas, splits } = frame.now;
    if (to && "tabAt" in to) return to.isOver ? { box: (frame.isAlone ? null : drawn(areas).splits[splits.indexOf(to.split)]) ?? WHOLE, isNew: true } : null;
    if (to) return { box: roomAt(areas, to), isNew: true };
    if (!at) return null;
    if ("split" in at) return { box: drawn(areas).splits[at.split] ?? WHOLE, isNew: false };
    return { box: roomAt(areas, placeOf(frame, at)!), isNew: true };
  });
  return <When when={box()}>{(it) => <div class="shade" classList={{ new: it().isNew }} style={styleOf(it().box)} />}</When>;
}
/** The border that is chosen, by its number. */
export const chosenLine = (): number | null => {
  const at = spot();
  return at && "line" in at ? at.line : null;
};

const percent = (n: number): string => `${n * 100}%`;
export const lineStyle = ({ flat, box }: Line): JSX.CSSProperties => ({ left: percent(box.left), top: percent(box.top), ...(flat ? { width: percent(box.width) } : { height: percent(box.height) }) });
/** `null`: another has the window for itself. */
export const styleOf = (box: Box | null): JSX.CSSProperties => (box ? { left: percent(box.left), top: percent(box.top), width: percent(box.width), height: percent(box.height) } : { display: "none" });
