// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { holdReadingPlace, readingPlaceOf, revealPlace } from "./readingPlace";

// K21 (C2916 D1): a fake layout. Each row has a top in the content; the scroller shows 800 px from scrollTop, and the
// browser clamps scrollTop to the content's height the way a real scroller does.
let frames: FrameRequestCallback[] = [];
let observers: { callback: ResizeObserverCallback; targets: Set<Element> }[] = [];
let scroller: HTMLDivElement;
let height = 10_000;
let top = 0;
const tops = new Map<Element, number>();

const runFrames = async (count = 2) => {
  for (let i = 0; i < count; i++) { for (const frame of frames.splice(0)) frame(0); await Promise.resolve(); await Promise.resolve(); }
};
const settle = async () => { for (let i = 0; i < 4; i++) await Promise.resolve(); };
const resized = () => { for (const observer of observers) observer.callback([], observer as unknown as ResizeObserver); };
const offsetOf = (row: Element) => row.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
function row(attrs: Record<string, string>, at: number, tag = "div"): HTMLElement {
  const el = document.createElement(tag);
  for (const [name, value] of Object.entries(attrs)) el.setAttribute(name, value);
  tops.set(el, at);
  el.getBoundingClientRect = () => ({ top: (tops.get(el) ?? 0) - top, bottom: (tops.get(el) ?? 0) - top + 30, height: 30 } as DOMRect);
  scroller.append(el);
  return el;
}
/** Everything from `from` down moves by `by` px (a row above grew or a row was inserted above). */
const shift = (from: number, by: number) => { for (const [el, at] of tops) if (at >= from) tops.set(el, at + by); height += by; };
const userScroll = async (to: number) => { scroller.scrollTop = to; scroller.dispatchEvent(new Event("scroll")); await runFrames(); };

beforeEach(() => {
  frames = []; observers = []; height = 10_000; top = 0; tops.clear();
  vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => { frames.push(callback); return frames.length; });
  vi.stubGlobal("ResizeObserver", class {
    targets = new Set<Element>();
    constructor(public callback: ResizeObserverCallback) { observers.push(this); }
    observe(target: Element) { this.targets.add(target); }
    disconnect() { this.targets.clear(); }
  });
  scroller = document.createElement("div");
  Object.defineProperty(scroller, "scrollHeight", { get: () => height });
  Object.defineProperty(scroller, "clientHeight", { get: () => 800 });
  Object.defineProperty(scroller, "scrollTop", { get: () => top, set: (value: number) => { top = Math.max(0, Math.min(value, height - 800)); } });
  scroller.getBoundingClientRect = () => ({ top: 0, bottom: 800, height: 800 } as DOMRect);
  document.body.append(scroller);
});

afterEach(() => { vi.unstubAllGlobals(); scroller.remove(); });

it("holds the reader's row when a row above it grows", async () => {
  for (let i = 0; i < 100; i++) row({ "data-block-id": `b${i}` }, i * 100);
  const release = holdReadingPlace(scroller);
  await userScroll(2_010);
  const reader = scroller.querySelector('[data-block-id="b21"]')!;
  expect(offsetOf(reader)).toBe(90);
  shift(1_000, 300);
  resized();
  expect(offsetOf(reader)).toBe(90);
  expect(readingPlaceOf(scroller)).toMatchObject({ candidates: { 0: { id: "b21", offset: 90 } } });
  release();
});

it("holds a Search result and a reference excerpt the same way (H1)", async () => {
  for (const [attrs, id] of [[{ "data-query-result": '["block","page","pages/S"]@31' }, '["block","page","pages/S"]@31'], [{ class: "reference-excerpt-row", "data-reference-block": "x7" }, "x7"]] as const) {
    tops.clear(); scroller.replaceChildren(); top = 0; height = 10_000;
    for (let i = 0; i < 20; i++) row({ "data-query-result": `hit ${i}` }, i * 100, "button");
    row(attrs, 2_050);
    for (let i = 21; i < 60; i++) row({ "data-query-result": `hit ${i}` }, i * 100, "button");
    const release = holdReadingPlace(scroller);
    await userScroll(2_000);
    expect(readingPlaceOf(scroller)).toMatchObject({ candidates: { 0: { id, offset: 50 } } });
    shift(500, 162);
    row({ "data-query-result": "a new hit above" }, 500, "button"); // a refresh adds a hit above the reader
    await settle();
    expect(readingPlaceOf(scroller)).toMatchObject({ candidates: { 0: { id, offset: 50 } } });
    expect(top).toBe(2_162);
    release();
  }
});

it("moves the place with someone else's scroll", async () => {
  for (let i = 0; i < 100; i++) row({ "data-block-id": `b${i}` }, i * 100);
  const release = holdReadingPlace(scroller);
  await userScroll(2_010);
  await userScroll(4_000);
  expect(readingPlaceOf(scroller)).toMatchObject({ candidates: { 0: { id: "b40", offset: 0 } } });
  release();
});

it("takes the browser's clamp after a shrink near the bottom for its own, not for a scroll (H3)", async () => {
  for (let i = 0; i < 100; i++) row({ "data-block-id": `b${i}` }, i * 100);
  const release = holdReadingPlace(scroller);
  await userScroll(9_170); // 30 px above the bottom (max 9,200)
  const reader = scroller.querySelector('[data-block-id="b92"]')!;
  expect(offsetOf(reader)).toBe(30);
  shift(1_000, -600); // a row above shrinks: the range ends at 8,600, and the browser clamps scrollTop to it
  scroller.scrollTop = top;
  scroller.dispatchEvent(new Event("scroll")); // the clamp's scroll event can come before the resize callback
  resized();
  await runFrames();
  expect(offsetOf(reader)).toBe(30);
  expect(top).toBe(8_570);
  release();
});

it("keeps the place while a reload takes its row away and brings it back (the feed's external day)", async () => {
  for (let i = 0; i < 60; i++) row({ "data-block-id": `b${i}` }, i * 100);
  const release = holdReadingPlace(scroller);
  await userScroll(3_050);
  const reader = scroller.querySelector('[data-block-id="b31"]')!;
  const after = [...scroller.children].slice(10);
  for (const el of after) el.remove(); // the reload: the days unmount, the range shrinks and the browser clamps
  height = 1_000; scroller.scrollTop = top;
  await settle();
  scroller.dispatchEvent(new Event("scroll"));
  await runFrames();
  for (const el of after) scroller.append(el); // the days come back, the one above 400 px longer
  height = 6_400;
  for (const el of after) tops.set(el, (tops.get(el) ?? 0) + 400);
  await settle();
  expect(offsetOf(reader)).toBe(50);
  release();
});

it("holds nothing at the very top", async () => {
  for (let i = 0; i < 100; i++) row({ "data-block-id": `b${i}` }, i * 100);
  const release = holdReadingPlace(scroller);
  expect(readingPlaceOf(scroller)).toBeNull();
  shift(0, 300);
  resized();
  expect(top).toBe(0);
  release();
});

it("takes the focused editor as the place while any of it is in view", async () => {
  for (let i = 0; i < 100; i++) row({ "data-block-id": `b${i}` }, i * 100);
  const release = holdReadingPlace(scroller);
  await userScroll(2_000);
  const editor = document.createElement("textarea");
  tops.set(editor, 2_400);
  editor.getBoundingClientRect = () => ({ top: 2_400 - top, bottom: 2_430 - top, height: 30 } as DOMRect);
  scroller.querySelector('[data-block-id="b24"]')!.append(editor);
  editor.focus();
  await runFrames();
  expect(readingPlaceOf(scroller)).toMatchObject({ candidates: { 0: { id: "b24", offset: 400 } } });
  shift(1_000, 250);
  resized();
  expect(editor.getBoundingClientRect().top).toBe(400);
  release();
});

it("writes nothing while a touch scrolls", async () => {
  for (let i = 0; i < 100; i++) row({ "data-block-id": `b${i}` }, i * 100);
  const release = holdReadingPlace(scroller);
  await userScroll(2_000);
  scroller.firstElementChild!.dispatchEvent(new Event("touchstart", { bubbles: true }));
  shift(1_000, 300);
  resized();
  expect(top).toBe(2_000);
  document.dispatchEvent(new Event("touchend"));
  release();
});

it("ends a reveal on a wheel and when it is no longer current, and the hold then takes the place in view", async () => {
  for (let i = 0; i < 100; i++) row({ "data-block-id": `b${i}` }, i * 100);
  const release = holdReadingPlace(scroller);
  const wheel = revealPlace(scroller, () => false, () => true, 600);
  await runFrames(2);
  document.dispatchEvent(new Event("wheel"));
  await expect(wheel).resolves.toBe(false);
  let current = true;
  const gone = revealPlace(scroller, () => { scroller.scrollTop = 4_000; return false; }, () => current, 600);
  await runFrames(2);
  current = false;
  await runFrames(1);
  await expect(gone).resolves.toBe(false);
  expect(readingPlaceOf(scroller)).toMatchObject({ candidates: { 0: { id: "b40", offset: 0 } } });
  release();
});

it("holds a focused editor even at the very top, where reading rows are not held", async () => {
  height = 800; // a short page: nothing to scroll yet
  for (let i = 0; i < 6; i++) row({ "data-block-id": `b${i}` }, i * 100);
  const release = holdReadingPlace(scroller);
  const editor = document.createElement("textarea");
  editor.getBoundingClientRect = () => ({ top: 500 + (tops.get(scroller.firstElementChild!) ?? 0) - top, bottom: 530 - top, height: 30 } as DOMRect);
  scroller.querySelector('[data-block-id="b5"]')!.append(editor);
  editor.focus();
  await runFrames();
  shift(0, 600); // an image above loads: the page becomes scrollable and the editor would leave the view
  resized();
  expect(editor.getBoundingClientRect().top).toBe(500);
  expect(top).toBe(600);
  release();
});

it("waits for the visible window on an upward jump past overscan", async () => {
  const below = row({ "data-block-id": "old" }, 7_000);
  scroller.prepend(row({ "data-block-id": "edge" }, 2_800));
  const release = holdReadingPlace(scroller);
  await userScroll(7_000);
  await userScroll(2_000);
  expect(readingPlaceOf(scroller)).toBeNull();
  below.remove();
  const here = row({ "data-block-id": "new" }, 2_040);
  scroller.prepend(here);
  await settle();
  shift(500, 300);
  resized();
  expect(offsetOf(here)).toBe(40);
  release();
});

it("keeps a surviving hit through consecutive removals and a later refresh", async () => {
  const hits = Array.from({ length: 10 }, (_, i) => row({ "data-query-result": String(i) }, 900 + 54 * i));
  const release = holdReadingPlace(scroller);
  await userScroll(900);
  for (const hit of hits.slice(0, 2)) {
    hit.remove();
    shift(800, -54);
    await settle();
    expect(offsetOf(hits[2]!)).toBe(108);
  }
  shift(800, 162);
  resized();
  expect(offsetOf(hits[2]!)).toBe(108);
  release();
});

it("holds a complete replacement even when no old row returns", async () => {
  const old = row({ "data-block-id": "lost" }, 2_020);
  const release = holdReadingPlace(scroller);
  await userScroll(2_000);
  old.remove();
  await settle();
  const current = row({ "data-block-id": "replacement" }, 2_070);
  await settle();
  shift(500, 295);
  resized();
  expect(offsetOf(current)).toBe(70);
  await userScroll(3_000);
  row({ "data-block-id": "lost" }, 2_500);
  await settle();
  expect(top).toBe(3_000);
  release();
});

it.each([0.75, 1.5, 2])("corrects a live and a saved place once at CSS zoom %s", async zoom => {
  const root = document.documentElement;
  root.style.zoom = String(zoom);
  Object.defineProperty(scroller, "offsetHeight", { value: 800 });
  scroller.getBoundingClientRect = () => new DOMRect(0, 0, 1000, 800 * zoom);
  const here = row({ "data-block-id": "here" }, 2_020);
  const rect = vi.fn(() => ({ top: (tops.get(here)! - top) * zoom, height: 30 } as DOMRect));
  here.getBoundingClientRect = rect;
  const release = holdReadingPlace(scroller);
  try {
    await userScroll(2_000);
    const saved = readingPlaceOf(scroller)!;
    shift(500, 300);
    expect(saved.target(scroller)).toBe(2_300);
    rect.mockClear();
    resized();
    expect(rect).toHaveBeenCalledTimes(3); // the correction, then the row once to find it and once to keep it
    expect(offsetOf(here)).toBe(20 * zoom);
  } finally { release(); root.style.zoom = ""; }
});

it("keeps an offset when CSS zoom already yields unscaled rectangles", async () => {
  document.documentElement.style.zoom = "1.5";
  Object.defineProperty(scroller, "offsetHeight", { value: 800 });
  const here = row({ "data-block-id": "reading" }, 2_020);
  const release = holdReadingPlace(scroller);
  try {
    await userScroll(2_000);
    shift(500, 300);
    resized();
    expect(offsetOf(here)).toBe(20);
  } finally { release(); document.documentElement.style.zoom = ""; }
});

it("retains a tall card covering the view inside a stationary parent", async () => {
  const parent = row({ "data-block-id": "parent" }, 0);
  const card = row({ "data-block-id": "card" }, 100);
  parent.append(card);
  for (const el of [parent, card]) el.getBoundingClientRect = () => new DOMRect(0, tops.get(el)! - top, 400, 1800);
  row({ "data-block-id": "below" }, 2_000);
  const release = holdReadingPlace(scroller);
  await userScroll(200);
  shift(80, 160);
  resized();
  expect(offsetOf(card)).toBe(-100);
  release();
});

it("returns from a clamped reload after holding temporary content", async () => {
  const here = row({ "data-block-id": "here" }, 3_050);
  const release = holdReadingPlace(scroller);
  await userScroll(3_000);
  height = 1_000;
  scroller.scrollTop = top;
  here.remove();
  const interim = row({ "data-block-id": "other" }, 230);
  await settle();
  shift(100, 50);
  resized();
  expect(offsetOf(interim)).toBe(30);
  height = 7_000;
  scroller.append(here);
  await settle();
  expect(offsetOf(here)).toBe(50);
  release();
});

it.each(["same", "other"])("keeps a focused replacement only in the same pane (%s)", async mode => {
  const block = row({ "data-block-id": "editing" }, 1_100);
  const old = document.createElement("textarea");
  block.append(old);
  old.getBoundingClientRect = () => new DOMRect(0, 1150 - top, 100, 40);
  old.focus();
  const release = holdReadingPlace(scroller);
  await userScroll(1_000);
  const replacement = document.createElement("textarea");
  replacement.getBoundingClientRect = () => new DOMRect(0, 1110 - top, 100, 40);
  block.remove();
  block.replaceChildren(replacement);
  (mode === "same" ? scroller : document.body).append(block);
  replacement.focus();
  await settle();
  expect(top).toBe(mode === "same" ? 960 : 1000);
  release();
  block.remove();
});

it("keeps momentum free until scrollend and disconnects the hold on unmount", async () => {
  const here = row({ "data-block-id": "here" }, 1_020);
  const release = holdReadingPlace(scroller);
  await userScroll(1_000);
  here.dispatchEvent(new Event("touchstart", { bubbles: true }));
  here.dispatchEvent(new Event("touchend", { bubbles: true }));
  await userScroll(1_010);
  shift(500, 300);
  resized();
  expect(top).toBe(1_010);
  await userScroll(1_300);
  scroller.dispatchEvent(new Event("scrollend"));
  shift(500, 150);
  resized();
  expect(offsetOf(here)).toBe(20);
  release();
  expect(readingPlaceOf(scroller)).toBeNull();
  expect(observers.every(o => o.targets.size === 0)).toBe(true);
});

it.each([350, 1300])("keeps the inside of a tall body ending at %i, even with a later child", async bottom => {
  const block = row({ "data-block-id": "code" }, 400);
  const body = document.createElement("div");
  body.className = "block-main";
  block.append(body);
  if (bottom > 800) block.append(row({ "data-block-id": "child" }, 2400));
  block.getBoundingClientRect = body.getBoundingClientRect = () => new DOMRect(0, tops.get(block)! - top, 300, bottom + 600);
  const release = holdReadingPlace(scroller);
  await userScroll(1000);
  shift(0, 6512);
  resized();
  expect(offsetOf(block)).toBe(-600);
  release();
});

it("does not hold a parent whose own body ends above a window gap", async () => {
  const parent = row({ "data-block-id": "parent" }, 0);
  parent.getBoundingClientRect = () => new DOMRect(0, -top, 300, 5000);
  const body = document.createElement("div");
  body.className = "block-main";
  body.getBoundingClientRect = () => new DOMRect(0, -top, 300, 40);
  parent.append(body);
  const release = holdReadingPlace(scroller);
  await userScroll(1000);
  expect(readingPlaceOf(scroller)).toBeNull();
  release();
});

it("keeps the first surviving saved key at its own offset, including the partially visible body", async () => {
  const tail = row({ "data-block-id": "tail" }, 990);
  const first = row({ "data-block-id": "first" }, 1020);
  const next = row({ "data-block-id": "next" }, 1080);
  const release = holdReadingPlace(scroller);
  await userScroll(1000);
  const saved = readingPlaceOf(scroller)!;
  first.remove();
  shift(0, 400);
  expect(saved.target(scroller)).toBe(1400);
  next.remove();
  shift(0, 100);
  expect(saved.target(scroller)).toBe(1500);
  expect(offsetOf(tail)).toBe(490);
  release();
});

it("closing the editor keeps the block in place when an earlier list shows the same block", async () => {
  row({ "data-block-id": "task" }, 1_000); // its copy in Scheduled & Deadline, above the day
  for (let i = 0; i < 60; i++) if (i !== 21) row({ "data-block-id": `b${i}` }, i * 100 + 3);
  const own = row({ "data-block-id": "task" }, 2_103);
  const editor = document.createElement("textarea");
  editor.getBoundingClientRect = () => own.getBoundingClientRect();
  own.append(editor);
  const release = holdReadingPlace(scroller);
  await userScroll(1_700);
  editor.focus();
  await runFrames();
  const before = offsetOf(own);
  editor.remove(); // Escape
  await settle();
  expect(offsetOf(own)).toBe(before);
  release();
});

it("closing the editor survives a growing list when an earlier list shows the same block", async () => {
  row({ "data-block-id": "task" }, 1_000); // its copy in Scheduled & Deadline, above the day
  for (let i = 0; i < 60; i++) if (i !== 21) row({ "data-block-id": `b${i}` }, i * 100 + 3);
  const own = row({ "data-block-id": "task" }, 2_103);
  const editor = document.createElement("textarea");
  editor.getBoundingClientRect = () => own.getBoundingClientRect();
  own.append(editor);
  const release = holdReadingPlace(scroller);
  await userScroll(1_700);
  editor.focus();
  await runFrames();
  const before = offsetOf(own);
  shift(500, 900); editor.remove(); // Escape while a list above grows
  await settle();
  expect(offsetOf(own)).toBe(before);
  release();
});

const hundred = (id = (i: number) => `b${i}`) => Array.from({ length: 100 }, (_, i) => row({ "data-block-id": id(i) }, i * 100));
const savedIds = () => (readingPlaceOf(scroller) as unknown as { candidates: { id: string }[] }).candidates.map(({ id }) => id);

it("leaving in the same frame as a scroll saves the scrolled place", async () => {
  hundred();
  const release = holdReadingPlace(scroller);
  await userScroll(2_000);
  scroller.scrollTop = 5_000;
  scroller.dispatchEvent(new Event("scroll")); // its frame has not run
  expect(readingPlaceOf(scroller)).toMatchObject({ candidates: { 0: { id: "b50", offset: 0 } } });
  release();
});

it("finds a replaced row at its own copy, not at an earlier copy of the same block", async () => {
  const old = hundred(i => i === 5 || i === 50 ? "twice" : `b${i}`)[50];
  const release = holdReadingPlace(scroller);
  await userScroll(5_000);
  old.replaceWith(row({ "data-block-id": "twice" }, 5_000));
  await settle();
  expect(top).toBe(5_000);
  release();
});

it("a row that outlives the first one keeps the offset it had last", async () => {
  const rows = hundred();
  const release = holdReadingPlace(scroller);
  await userScroll(2_000);
  shift(2_100, 200); // the first row grew
  resized();
  const before = offsetOf(rows[21]);
  rows[20].remove();
  await settle();
  expect(offsetOf(rows[21])).toBe(before);
  release();
});

it("does not take back, after a touch, what the finger was shown", async () => {
  hundred();
  const release = holdReadingPlace(scroller);
  await userScroll(2_000);
  scroller.dispatchEvent(new Event("touchstart", { bubbles: true }));
  shift(1_000, 300);
  resized();
  scroller.dispatchEvent(new Event("touchend", { bubbles: true }));
  scroller.dispatchEvent(new Event("scrollend", { bubbles: true }));
  resized();
  await settle();
  expect(top).toBe(2_000);
  release();
});

it("saves the cards in view of every column of a board", async () => {
  for (let c = 0; c < 3; c++) {
    const column = row({}, 0);
    column.getBoundingClientRect = () => ({ top: -top, bottom: 4_000 - top, height: 4_000 } as DOMRect);
    for (let i = 0; i < 40; i++) column.append(row({ "data-block-id": `c${c}-${i}` }, i * 100));
  }
  const release = holdReadingPlace(scroller);
  await userScroll(1_000);
  expect(new Set(savedIds().map(id => id.slice(0, 2)))).toEqual(new Set(["c0", "c1", "c2"]));
  release();
});

/** A query shown as a board, its columns starting together and ending apart. */
function board(...sizes: number[]) {
  return sizes.map((size, c) => {
    const column = row({}, 0);
    column.getBoundingClientRect = () => ({ top: tops.get(column)! - top, bottom: tops.get(column)! + size * 100 - top, height: size * 100 } as DOMRect);
    for (let i = 0; i < size; i++) column.append(row({ "data-block-id": `c${c}-${i}` }, i * 100));
    return column;
  });
}

it.each([[60, 5, 5], [5, 60, 5], [5, 5, 60]])("holds the reader's card on a board with columns of %i, %i and %i results", async (...sizes) => {
  const columns = board(...sizes);
  const release = holdReadingPlace(scroller);
  await userScroll(2_000);
  const card = columns[sizes.indexOf(60)].children[20];
  shift(0, 300); // the text above the board grew
  resized();
  expect(offsetOf(card)).toBe(0);
  release();
});

it("comes back to the card that was on top of a board whose columns end apart", async () => {
  board(60, 5, 5);
  const release = holdReadingPlace(scroller);
  await userScroll(2_000);
  const place = readingPlaceOf(scroller)!;
  release();
  scroller.replaceChildren(); tops.clear(); top = 0;
  board(60, 5, 5);
  expect(place.target(scroller)).toBe(2_000);
});

it("keeps a partly scrolled journal title beside its page buttons", async () => {
  const wrapper = document.createElement("div");
  wrapper.style.display = "contents";
  const title = row({ class: "journal-title" }, 990, "h1");
  title.textContent = "Dec 22nd, 2026";
  wrapper.append(title);
  scroller.append(wrapper);
  row({ class: "page-title-actions" }, 990);
  const release = holdReadingPlace(scroller);
  await userScroll(1_000);
  expect(savedIds()).toEqual(["Dec 22nd, 2026"]);
  release();
});

it("keeps a journal title whose wrapper has no box of its own", async () => {
  row({ "data-block-id": "above" }, 900);
  const wrapper = document.createElement("div"); // `.page-title-main`: a contents box measures 0 by 0
  wrapper.style.display = "contents";
  const title = row({ class: "journal-title" }, 1_020, "h1");
  title.textContent = "Dec 22nd, 2026";
  wrapper.append(title);
  scroller.append(wrapper);
  row({ "data-block-id": "below" }, 1_200);
  const release = holdReadingPlace(scroller);
  await userScroll(1_000);
  expect(savedIds()).toEqual(["Dec 22nd, 2026", "below"]);
  release();
});

it("a scroll measures the rows near the view, not the page", async () => {
  let measured = 0;
  for (let i = 0; i < 2_000; i++) {
    const el = row({ "data-block-id": `b${i}` }, i * 100), rect = el.getBoundingClientRect;
    el.getBoundingClientRect = () => { measured++; return rect(); };
  }
  height = 200_000;
  const release = holdReadingPlace(scroller);
  await userScroll(150_000);
  measured = 0;
  await userScroll(150_100);
  expect(measured).toBeGreaterThan(0);
  expect(measured).toBeLessThanOrEqual(24); // the page has 2,000 rows
  release();
});
