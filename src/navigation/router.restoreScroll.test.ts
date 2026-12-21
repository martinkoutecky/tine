// @vitest-environment jsdom
import { fromRow } from "../names";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createPaneRouter } from "./router";
import { registerOutlineWindow } from "./outlineViewport";
import { holdReadingPlace } from "./readingPlace";
import { createRoot } from "solid-js";

// GH #848: a reference read can answer long after a page shows, so coming back to a deep position keeps
// pursuing it while the page grows, and the row in view wins over the old pixel offset.
let frames: FrameRequestCallback[] = [];
let scroller: HTMLDivElement;
let height = 800;

async function runFrames(count: number) {
  for (let i = 0; i < count; i++) {
    for (const frame of frames.splice(0)) frame(0);
    await Promise.resolve();
    await Promise.resolve();
  }
}

async function leaveDeepPage(snapshotWhileLoading = false) {
  const router = createPaneRouter(`restore-test-${Math.random()}`);
  router.setScrollerElement(scroller);
  router.openPageTarget(fromRow({ name: "Deep", pageKind: "page" }));
  height = 20_000;
  router.restoreScrollFor(router.route());
  await runFrames(1);
  scroller.scrollTop = 9_000;
  router.openPageTarget(fromRow({ name: "Other", pageKind: "page" }));
  height = 800;
  scroller.scrollTop = 0;
  router.restoreScrollFor(router.route());
  await runFrames(1);
  router.goBack();
  if (snapshotWhileLoading) router.snapshot();
  router.restoreScrollFor(router.route());
  return router;
}

beforeEach(() => {
  frames = [];
  height = 800;
  vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => { frames.push(callback); return frames.length; });
  scroller = document.createElement("div");
  scroller.className = "main-content";
  scroller.getBoundingClientRect = () => ({ top: 0, bottom: 800, height: 800 } as DOMRect);
  Object.defineProperty(scroller, "scrollHeight", { get: () => height });
  Object.defineProperty(scroller, "clientHeight", { get: () => 800 });
  document.body.append(scroller);
});

it("returns to the next surviving row once and lets live growth move the scroll from then on", async () => {
  height = 20000;
  let at = 9040;
  const rows = ["lost", "survivor"].map((id, i) => {
    const row = document.createElement("div");
    row.dataset.blockId = id;
    row.getBoundingClientRect = () => new DOMRect(0, at + 50 * i - scroller.scrollTop, 300, 40);
    scroller.append(row);
    return row;
  });
  const release = holdReadingPlace(scroller);
  try {
    const router = createPaneRouter("survivor");
    router.setScrollerElement(scroller);
    router.openPageTarget(fromRow({ name: "Deep", pageKind: "page" }));
    router.restoreScrollFor(router.route());
    await runFrames(2);
    scroller.scrollTop = 9000;
    scroller.dispatchEvent(new Event("scroll"));
    await runFrames(2);
    router.openPageTarget(fromRow({ name: "Away", pageKind: "page" }));
    rows[0].remove();
    scroller.scrollTop = 0;
    at += 250;
    router.goBack();
    router.restoreScrollFor(router.route());
    await runFrames(3);
    expect(rows[1].getBoundingClientRect().top).toBe(90);
    at += 625;
    scroller.append(document.createElement("div"));
    await runFrames(3);
    expect(rows[1].getBoundingClientRect().top).toBe(90);
    expect(frames).toHaveLength(0);
  } finally { release(); }
});

afterEach(() => {
  vi.unstubAllGlobals();
  scroller.remove();
  delete (document as { elementFromPoint?: unknown }).elementFromPoint;
});

it("keeps the pane router live after the surface that created it is disposed", () => {
  let router!: ReturnType<typeof createPaneRouter>;
  const dispose = createRoot(dispose => { router = createPaneRouter("retained-pane"); return dispose; });
  router.openPageTarget(fromRow({ name: "Before", pageKind: "page" }));
  dispose();
  router.openPageTarget(fromRow({ name: "After", pageKind: "page" }));
  expect(router.route()).toMatchObject({ kind: "page", name: "After" });
});

it("reaches a deep position when the page grows long after it showed", async () => {
  await leaveDeepPage();
  await runFrames(200); // more than three seconds of frames with a short page
  expect(scroller.scrollTop).toBe(0);
  height = 20_000;
  await runFrames(1);
  expect(scroller.scrollTop).toBe(9_000);
});

it("keeps the reading position when a session snapshot runs while the returning page is loading", async () => {
  await leaveDeepPage(true);
  height = 20_000;
  await runFrames(2);
  expect(scroller.scrollTop).toBe(9_000);
});

it("does no layout work for a snapshot before the destination owns its scroll position", async () => {
  const router = await leaveDeepPage();
  const layout = vi.spyOn(scroller, "getBoundingClientRect");
  router.snapshot();
  expect(layout).not.toHaveBeenCalled();
  layout.mockRestore();
});

it("keeps the saved position through snapshots before and after the first short layout", async () => {
  const router = await leaveDeepPage();
  router.snapshot();
  await runFrames(2);
  router.snapshot();
  router.openPageTarget(fromRow({ name: "Away again", pageKind: "page" }));
  router.restoreScrollFor(router.route());
  await runFrames(1);
  router.goBack();
  router.restoreScrollFor(router.route());
  height = 20_000;
  await runFrames(2);
  expect(scroller.scrollTop).toBe(9_000);
});

it("keeps the position when returning before the intermediate view was positioned", async () => {
  const router = await leaveDeepPage();
  height = 20_000;
  await runFrames(2);
  router.openPageTarget(fromRow({ name: "Still loading", pageKind: "page" }));
  height = 800;
  scroller.scrollTop = 0;
  router.goBack();
  router.snapshot();
  router.restoreScrollFor(router.route());
  height = 20_000;
  await runFrames(2);
  expect(scroller.scrollTop).toBe(9_000);
});

it("keeps the saved position when the pane scroller remounts on the same route", async () => {
  const router = await leaveDeepPage();
  height = 20_000;
  await runFrames(2);
  router.snapshot();
  router.setScrollerElement(null);
  scroller.scrollTop = 0;
  router.setScrollerElement(scroller);
  router.snapshot();
  router.restoreScrollFor(router.route());
  await runFrames(2);
  expect(scroller.scrollTop).toBe(9_000);
});

it("restores each tab's own position when the rendered route has the same value", async () => {
  const router = await leaveDeepPage();
  height = 20_000;
  await runFrames(2);
  const firstTab = router.activeId();
  const renderedRoute = router.route();
  router.openInNewTab({ kind: "page", name: "Deep", pageKind: "page" }, true);
  router.restoreScrollFor(renderedRoute);
  await runFrames(1);
  expect(scroller.scrollTop).toBe(0);
  scroller.scrollTop = 3_000;
  router.setActiveTab(firstTab);
  router.snapshot();
  router.restoreScrollFor(router.route());
  await runFrames(2);
  expect(scroller.scrollTop).toBe(9_000);
});

it("remembers deliberate user scrolling after an interrupted restore", async () => {
  const router = await leaveDeepPage();
  await runFrames(2);
  document.dispatchEvent(new Event("wheel"));
  await Promise.resolve(); // the scroll a wheel causes comes in a later task than the wheel
  height = 20_000;
  scroller.scrollTop = 2_000;
  scroller.dispatchEvent(new Event("scroll"));
  router.goForward();
  router.restoreScrollFor(router.route());
  await runFrames(1);
  router.goBack();
  router.restoreScrollFor(router.route());
  await runFrames(2);
  expect(scroller.scrollTop).toBe(2_000);
});

it("remembers the reader's new position after a background tab closes during the restore", async () => {
  const router = await leaveDeepPage();
  const shown = router.activeId();
  router.openInNewTab({ kind: "page", name: "Background", pageKind: "page" });
  const background = router.tabs().find((tab) => tab.id !== shown)!.id;
  await router.closeTab(background);
  height = 20_000;
  await runFrames(3); // the restore reaches its position after the unrelated tab change
  expect(scroller.scrollTop).toBe(9_000);
  document.dispatchEvent(new Event("wheel"));
  scroller.scrollTop = 2_000;
  scroller.dispatchEvent(new Event("scroll"));
  router.goForward();
  router.restoreScrollFor(router.route());
  await runFrames(1);
  router.goBack();
  router.restoreScrollFor(router.route());
  await runFrames(2);
  expect(scroller.scrollTop).toBe(2_000);
});

it("remembers the reader's new position when the page is permanently shorter than the saved offset", async () => {
  const router = await leaveDeepPage();
  height = 2_000;
  await runFrames(600); // the reveal's frame budget ends a restore the shorter page cannot reach
  scroller.scrollTop = 500;
  router.goForward();
  router.restoreScrollFor(router.route());
  await runFrames(1);
  router.goBack();
  router.restoreScrollFor(router.route());
  await runFrames(2);
  expect(scroller.scrollTop).toBe(500);
});

it("puts the row that was in view back when the rows above it changed height", async () => {
  const row = document.createElement("div");
  row.dataset.blockId = "reading-here";
  scroller.append(row);
  (document as { elementFromPoint?: unknown }).elementFromPoint = () => row;
  let rowTopInContent = 9_010;
  row.getBoundingClientRect = () => ({ top: rowTopInContent - scroller.scrollTop, height: 20 } as DOMRect);
  const release = holdReadingPlace(scroller);
  try {
    const router = createPaneRouter(`restore-test-${Math.random()}`);
    router.setScrollerElement(scroller);
    router.openPageTarget(fromRow({ name: "Deep", pageKind: "page" }));
    height = 20_000;
    router.restoreScrollFor(router.route());
    await runFrames(1);
    scroller.scrollTop = 9_000;
    scroller.dispatchEvent(new Event("scroll"));
    await runFrames(1); // the hold takes the reader's row: reading-here, 10 px below the top
    router.openPageTarget(fromRow({ name: "Other", pageKind: "page" }));
    height = 800;
    router.goBack();
    router.restoreScrollFor(router.route());
    height = 20_000;
    rowTopInContent = 9_510; // a group above measured 500 px taller than its reservation
    await runFrames(2);
    expect(scroller.scrollTop).toBe(9_500);
  } finally { release(); }
});

for (const [what, gesture] of [
  ["Alt before Alt+Right", () => document.dispatchEvent(new KeyboardEvent("keydown", { key: "Alt" }))],
  ["a click on a navigation control", () => document.dispatchEvent(new Event("pointerdown"))],
] as const) {
  it(`keeps the saved position when ${what} comes while the returning page is still loading`, async () => {
    const router = await leaveDeepPage();
    await runFrames(1);
    gesture();
    router.goForward();
    router.restoreScrollFor(router.route());
    await runFrames(1);
    router.goBack();
    height = 20_000;
    router.restoreScrollFor(router.route());
    await runFrames(2);
    expect(scroller.scrollTop).toBe(9_000);
  });
}

it("keeps the saved position when Alt is pressed in a workspace window while the returning page is loading", async () => {
  const frame = document.createElement("iframe");
  document.body.append(frame);
  const win = frame.contentWindow! as Window & typeof globalThis;
  (win as { requestAnimationFrame: unknown }).requestAnimationFrame = (callback: FrameRequestCallback) => { frames.push(callback); return frames.length; };
  const main = scroller;
  scroller = win.document.createElement("div");
  Object.defineProperty(scroller, "scrollHeight", { get: () => height });
  Object.defineProperty(scroller, "clientHeight", { get: () => 800 });
  win.document.body.append(scroller);
  try {
    const router = await leaveDeepPage();
    await runFrames(1);
    win.document.dispatchEvent(new win.KeyboardEvent("keydown", { key: "Alt" }));
    height = 20_000;
    await runFrames(2);
    expect(scroller.scrollTop).toBe(9_000);
    void router;
  } finally { scroller.remove(); scroller = main; frame.remove(); }
});

it("keeps at most one interrupted restore waiting for the reader's scroll on a pane scroller", async () => {
  const waiting = new Set<EventListenerOrEventListenerObject>();
  const add = scroller.addEventListener.bind(scroller);
  const remove = scroller.removeEventListener.bind(scroller);
  scroller.addEventListener = ((type: string, listener: EventListenerOrEventListenerObject, options?: AddEventListenerOptions) => {
    if (type === "scroll") waiting.add(listener);
    add(type, listener, options);
  }) as typeof scroller.addEventListener;
  scroller.removeEventListener = ((type: string, listener: EventListenerOrEventListenerObject, options?: EventListenerOptions) => {
    if (type === "scroll") waiting.delete(listener);
    remove(type, listener, options);
  }) as typeof scroller.removeEventListener;
  const router = await leaveDeepPage(); // a short loading view: every visit is interrupted before it can position
  for (let visit = 0; visit < 100; visit++) {
    router.restoreScrollFor(router.route());
    await runFrames(1);
    document.dispatchEvent(new Event("pointerdown")); // Back/Forward clicks, no scrolling
    await runFrames(1);
  }
  expect(waiting.size).toBeLessThanOrEqual(1);
});

it("stops pursuing on the first user gesture", async () => {
  await leaveDeepPage();
  await runFrames(2);
  document.dispatchEvent(new Event("wheel"));
  height = 20_000;
  await runFrames(5);
  expect(scroller.scrollTop).toBe(0);
});

it("does not take the key press that asked for the navigation as a gesture", async () => {
  await leaveDeepPage();
  document.dispatchEvent(new Event("keydown")); // still being dispatched when restoration starts
  height = 20_000;
  await runFrames(2);
  expect(scroller.scrollTop).toBe(9_000);
});

it("ends once position and height have held, so a later user scroll is left alone", async () => {
  await leaveDeepPage();
  height = 20_000;
  await runFrames(40);
  expect(frames).toHaveLength(0);
});

it("a stable route() read searches no tabs, however many are open", () => {
  const router = createPaneRouter(`restore-test-${Math.random()}`);
  for (let i = 0; i < 300; i++) router.openInNewTab({ kind: "page", name: `Tab ${i}`, pageKind: "page" }, true);
  const search = vi.spyOn(Array.prototype, "find");
  const searchIndex = vi.spyOn(Array.prototype, "findIndex");
  try {
    for (let i = 0; i < 1_000; i++) router.route();
    expect(search.mock.calls.length + searchIndex.mock.calls.length).toBe(0);
  } finally { search.mockRestore(); searchIndex.mockRestore(); }
});

it("brings back the reading block when the windowing holds it unmounted and the pixel offset lands elsewhere", async () => {
  // The window geometry changed since the anchor was saved: the old 9,000 px now shows other blocks, and the reading
  // block sits at 15,000 px in a window the outline has not mounted.
  height = 20_000;
  let rowAt = 9_040;
  const host = document.createElement("div");
  scroller.append(host);
  const mount = () => {
    if (host.firstChild) return;
    const row = document.createElement("div");
    row.className = "ls-block";
    row.setAttribute("data-block-id", "reading-block");
    row.getBoundingClientRect = () => ({ top: rowAt - scroller.scrollTop, height: 20 } as DOMRect);
    host.append(row);
  };
  mount();
  const release = holdReadingPlace(scroller);
  const unregister = registerOutlineWindow(["reading-block"], host, mount);
  try {
    const router = createPaneRouter(`restore-test-${Math.random()}`);
    router.setScrollerElement(scroller);
    router.openPageTarget(fromRow({ name: "Deep", pageKind: "page" }));
    router.restoreScrollFor(router.route());
    await runFrames(1);
    scroller.scrollTop = 9_000;
    scroller.dispatchEvent(new Event("scroll"));
    await runFrames(1); // the hold takes reading-block, 40 px below the top
    router.openPageTarget(fromRow({ name: "Other", pageKind: "page" }));
    host.replaceChildren();
    rowAt = 15_000;
    router.goBack();
    router.restoreScrollFor(router.route());
    await runFrames(40);
    const row = scroller.querySelector<HTMLElement>('[data-block-id="reading-block"]');
    expect(row).not.toBeNull();
    expect(row!.getBoundingClientRect().top - scroller.getBoundingClientRect().top).toBe(40);
  } finally { release(); unregister(); host.remove(); }
});

it("waits for the saved row while the returning page is still loading, then puts it back", async () => {
  height = 20_000;
  let rowAt = 9_040;
  const row = document.createElement("div");
  row.setAttribute("data-block-id", "late-row");
  row.getBoundingClientRect = () => ({ top: rowAt - scroller.scrollTop, height: 20 } as DOMRect);
  scroller.append(row);
  const release = holdReadingPlace(scroller);
  try {
    const router = createPaneRouter(`restore-test-${Math.random()}`);
    router.setScrollerElement(scroller);
    router.openPageTarget(fromRow({ name: "Deep", pageKind: "page" }));
    router.restoreScrollFor(router.route());
    await runFrames(1);
    scroller.scrollTop = 9_000;
    scroller.dispatchEvent(new Event("scroll"));
    await runFrames(1); // the hold takes late-row, 40 px below the top
    router.openPageTarget(fromRow({ name: "Other", pageKind: "page" }));
    row.remove();
    router.goBack();
    router.restoreScrollFor(router.route());
    await runFrames(3); // the page is long enough for the saved offset, but its row has not mounted yet
    rowAt = 9_640; // rows above it came in 600 px taller
    scroller.append(row);
    await runFrames(3);
    expect(row.getBoundingClientRect().top - scroller.getBoundingClientRect().top).toBe(40);
  } finally { release(); }
});

it("releases a quiet layout after losing every saved row once the destination is entered", async () => {
  height = 20000;
  const row = document.createElement("div");
  row.dataset.blockId = "gone";
  row.getBoundingClientRect = () => new DOMRect(0, 9040 - scroller.scrollTop, 300, 40);
  scroller.append(row);
  const release = holdReadingPlace(scroller);
  try {
    const router = createPaneRouter("lost");
    router.setScrollerElement(scroller);
    router.openPageTarget(fromRow({ name: "Deep", pageKind: "page" }));
    router.restoreScrollFor(router.route());
    await runFrames(2);
    scroller.scrollTop = 9000;
    scroller.dispatchEvent(new Event("scroll"));
    await runFrames(2);
    router.openPageTarget(fromRow({ name: "Away", pageKind: "page" }));
    row.remove();
    scroller.scrollTop = 0;
    const setter = vi.spyOn(scroller, "scrollTop", "set");
    router.goBack();
    router.restoreScrollFor(router.route());
    await runFrames(40);
    expect(scroller.scrollTop).toBe(9000);
    expect(setter).toHaveBeenCalledTimes(1);
    expect(frames).toHaveLength(0);
  } finally { release(); }
});

it("H8: keeps waiting when the saved row's target is clamped above max while content below mounts", async () => {
  height = 4000;
  const row = document.createElement("div");
  row.dataset.blockId = "body-row";
  row.getBoundingClientRect = () => new DOMRect(0, 1104 - scroller.scrollTop, 300, 40);
  scroller.append(row);
  const release = holdReadingPlace(scroller);
  try {
    const router = createPaneRouter("clamped-below");
    router.setScrollerElement(scroller);
    router.openPageTarget(fromRow({ name: "BodyPlusRefs", pageKind: "page" }));
    router.restoreScrollFor(router.route());
    await runFrames(2);
    scroller.scrollTop = 1050;
    scroller.dispatchEvent(new Event("scroll"));
    await runFrames(2);
    router.openPageTarget(fromRow({ name: "Away", pageKind: "page" }));
    scroller.scrollTop = 0;
    height = 1436; // max = 636 < 1050 while Linked References / Embed below has not mounted yet
    router.goBack();
    router.restoreScrollFor(router.route());
    await runFrames(5);
    expect(scroller.scrollTop).toBe(636);
    expect(frames.length).toBeGreaterThan(0);
    height = 4000; // async section below mounts
    await runFrames(3);
    expect(scroller.scrollTop).toBe(1050);
    expect(row.getBoundingClientRect().top).toBe(54);
    expect(frames).toHaveLength(0);
  } finally { release(); }
});

it("H8: keeps waiting when the saved row's target is clamped at zero while a slow image above loads", async () => {
  height = 2400;
  let at = 1681;
  const row = document.createElement("div");
  row.dataset.blockId = "after-img";
  row.getBoundingClientRect = () => new DOMRect(0, at - scroller.scrollTop, 300, 40);
  scroller.append(row);
  const release = holdReadingPlace(scroller);
  try {
    const router = createPaneRouter("clamped-above");
    router.setScrollerElement(scroller);
    router.openPageTarget(fromRow({ name: "SlowImgShort", pageKind: "page" }));
    router.restoreScrollFor(router.route());
    await runFrames(2);
    scroller.scrollTop = 1450;
    scroller.dispatchEvent(new Event("scroll"));
    await runFrames(2);
    router.openPageTarget(fromRow({ name: "Away", pageKind: "page" }));
    scroller.scrollTop = 0;
    height = 1000; // max = 200 < 1450 while the 1600 px image above has not loaded
    at = 81; // anchored = 81 - 231 = -150, clamped to 0
    router.goBack();
    router.restoreScrollFor(router.route());
    await runFrames(45); // > 30 quiet frames (e.g. 750 ms image)
    expect(frames.length).toBeGreaterThan(0);
    height = 2400;
    at = 1681; // slow image arrives
    await runFrames(3);
    expect(scroller.scrollTop).toBe(1450);
    expect(row.getBoundingClientRect().top).toBe(231);
    expect(frames).toHaveLength(0);
  } finally { release(); }
});

it("H9: does not abandon a restore after 30 quiet frames while the destination is not entered, and still releases on gesture", async () => {
  height = 20000;
  const row = document.createElement("div");
  row.dataset.blockId = "gone-slow";
  row.getBoundingClientRect = () => new DOMRect(0, 9040 - scroller.scrollTop, 300, 40);
  scroller.append(row);
  const release = holdReadingPlace(scroller);
  try {
    const router = createPaneRouter("slow-unentered");
    router.setScrollerElement(scroller);
    router.openPageTarget(fromRow({ name: "DeepSlow", pageKind: "page" }));
    router.restoreScrollFor(router.route());
    await runFrames(2);
    scroller.scrollTop = 9000;
    scroller.dispatchEvent(new Event("scroll"));
    await runFrames(2);
    router.openPageTarget(fromRow({ name: "Away", pageKind: "page" }));
    row.remove();
    scroller.scrollTop = 0;
    height = 1000; // max = 200 < 9000 (!entered) while slow image or deep feed loads
    router.goBack();
    router.restoreScrollFor(router.route());
    await runFrames(45); // > 30 quiet frames
    expect(frames.length).toBeGreaterThan(0);
    height = 20000; // slow image / deep feed arrives
    await runFrames(3);
    expect(scroller.scrollTop).toBe(9000);
    await runFrames(35); // now entered, 30 quiet frames releases
    expect(frames).toHaveLength(0);

    // A user gesture while !entered still releases immediately.
    router.openPageTarget(fromRow({ name: "Away", pageKind: "page" }));
    scroller.scrollTop = 0;
    height = 1000;
    router.goBack();
    router.restoreScrollFor(router.route());
    await runFrames(5);
    expect(frames.length).toBeGreaterThan(0);
    document.dispatchEvent(new Event("wheel"));
    await runFrames(2);
    expect(frames).toHaveLength(0);
  } finally { release(); }
});

it("claims scroll ownership synchronously on frame placement and on an immediate scroll after gesture", async () => {
  const router = await leaveDeepPage();
  height = 20_000;
  for (const frame of frames.splice(0)) frame(0);
  scroller.scrollTop = 1_234;
  expect(router.snapshot().scrolls).toEqual([1_234]);

  const interrupted = await leaveDeepPage();
  for (const frame of frames.splice(0)) frame(0);
  document.dispatchEvent(new Event("wheel"));
  height = 20_000;
  scroller.scrollTop = 2_345;
  scroller.dispatchEvent(new Event("scroll"));
  expect(interrupted.snapshot().scrolls).toEqual([2_345]);
});
