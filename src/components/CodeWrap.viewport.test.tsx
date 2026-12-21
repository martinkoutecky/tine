import { afterEach, expect, it, vi } from "vitest";
import { backend } from "../interface/backend";
import { changeCodeWrapping, codeWrapping } from "../codeDisplay";
import { holdReadingPlace } from "../navigation/readingPlace";
import { registerWindow } from "../windowRealm";

function observe(scroller: HTMLElement) {
  let resize!: ResizeObserverCallback;
  const win = scroller.ownerDocument.defaultView!;
  const descriptor = Object.getOwnPropertyDescriptor(win, "ResizeObserver");
  Object.defineProperty(win, "ResizeObserver", {configurable: true, value: class {
    constructor(cb: ResizeObserverCallback) { resize = cb; }
    observe() {}
    disconnect() {}
  }});
  const release = holdReadingPlace(scroller);
  if (descriptor) Object.defineProperty(win, "ResizeObserver", descriptor);
  else Reflect.deleteProperty(win, "ResizeObserver");
  return { release, resized: () => resize([], {} as ResizeObserver) };
}

afterEach(() => {
  document.body.replaceChildren();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

it.each([false, true])("shrink clamp retains the viewport (focused editor: %s)", async focused => {
  vi.spyOn(backend(), "setAppString").mockResolvedValue();
  const frames: FrameRequestCallback[] = [];
  vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => { frames.push(cb); return frames.length; });
  changeCodeWrapping(true);
  const scroller = document.createElement("div"); scroller.className = "main-content";
  const block = document.createElement("div"); block.dataset.blockId = "reading";
  const editor = document.createElement("textarea");
  block.append(editor); scroller.append(block); document.body.append(scroller);
  if (focused) editor.focus();
  Object.defineProperty(scroller, "clientHeight", { get: () => 200 });
  Object.defineProperty(scroller, "scrollHeight", { get: () => codeWrapping() ? 1000 : 400 });
  let scroll = 580;
  Object.defineProperty(scroller, "scrollTop", {
    get: () => scroll = Math.min(scroll, scroller.scrollHeight - scroller.clientHeight),
    set: value => { scroll = Math.max(0, Math.min(value, scroller.scrollHeight - scroller.clientHeight)); },
  });
  vi.spyOn(scroller, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, 800, 200));
  const rect = () => ({ height: 40, top: (codeWrapping() ? 600 : 80) - scroller.scrollTop, bottom: (codeWrapping() ? 640 : 120) - scroller.scrollTop } as DOMRect);
  vi.spyOn(block, "getBoundingClientRect").mockImplementation(rect);
  vi.spyOn(editor, "getBoundingClientRect").mockImplementation(rect);
  const anchor = observe(scroller);
  const before = rect().top;
  changeCodeWrapping(false);
  await Promise.resolve();
  for (const frame of frames.splice(0)) frame(0);
  anchor.resized();
  expect(rect().top).toBe(before);
  anchor.release();
});

it("wrap retains a visible descendant within a long outline parent", () => {
  vi.spyOn(backend(), "setAppString").mockResolvedValue();
  changeCodeWrapping(false);
  const scroller = document.createElement("div"); scroller.className = "main-content";
  const parent = document.createElement("div"); parent.dataset.blockId = "parent";
  const code = document.createElement("div"); code.dataset.blockId = "code-above";
  const marker = document.createElement("div"); marker.dataset.blockId = "visible-marker";
  parent.append(code, marker); scroller.append(parent); document.body.append(scroller);
  scroller.scrollTop = 500;
  vi.spyOn(scroller, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, 800, 200));
  vi.spyOn(parent, "getBoundingClientRect").mockImplementation(() => ({ height: 40, top: 100 - scroller.scrollTop, bottom: 1000 + (codeWrapping() ? 160 : 0) - scroller.scrollTop } as DOMRect));
  vi.spyOn(code, "getBoundingClientRect").mockImplementation(() => ({ height: 40, top: 140 - scroller.scrollTop, bottom: 490 + (codeWrapping() ? 160 : 0) - scroller.scrollTop } as DOMRect));
  vi.spyOn(marker, "getBoundingClientRect").mockImplementation(() => ({ height: 40, top: 520 + (codeWrapping() ? 160 : 0) - scroller.scrollTop, bottom: 560 + (codeWrapping() ? 160 : 0) - scroller.scrollTop } as DOMRect));
  const anchor = observe(scroller);
  const before = marker.getBoundingClientRect().top;
  changeCodeWrapping(true);
  anchor.resized();
  expect(marker.getBoundingClientRect().top).toBe(before);
  anchor.release();
});

it("keeps the intersecting descendant when a tall card fills the viewport", () => {
  const scroller = document.createElement("div"); scroller.className = "main-content";
  const parent = document.createElement("div"); parent.dataset.blockId = "parent";
  const code = document.createElement("div"); code.dataset.blockId = "tall-card";
  const below = document.createElement("div"); below.dataset.blockId = "below-viewport";
  parent.append(code, below); scroller.append(parent); document.body.append(scroller);
  scroller.scrollTop = 200;
  let growth = 0;
  const rect = (top: number, bottom: number) => ({ height: 40, top: top - scroller.scrollTop, bottom: bottom - scroller.scrollTop } as DOMRect);
  vi.spyOn(scroller, "getBoundingClientRect").mockReturnValue({ height: 40, top: 0, bottom: 500 } as DOMRect);
  vi.spyOn(parent, "getBoundingClientRect").mockImplementation(() => rect(0, 2000 + growth));
  vi.spyOn(code, "getBoundingClientRect").mockImplementation(() => rect(100 + growth, 1500 + growth));
  vi.spyOn(below, "getBoundingClientRect").mockImplementation(() => rect(1500 + 2 * growth, 1600 + 2 * growth));
  const anchor = observe(scroller);
  growth = 160; anchor.resized();
  expect(code.getBoundingClientRect().top).toBe(-100);
  anchor.release();
});

it("holds in a registered secondary window and skips a removed pane", () => {
  vi.spyOn(backend(), "setAppString").mockResolvedValue();
  changeCodeWrapping(false);
  const frame = document.createElement("iframe"); document.body.append(frame);
  const unregister = registerWindow("review-popup", frame.contentWindow!);
  const scroller = frame.contentDocument!.createElement("div"); scroller.className = "main-content";
  const block = frame.contentDocument!.createElement("div"); block.dataset.blockId = "reading";
  scroller.append(block); frame.contentDocument!.body.append(scroller);
  scroller.scrollTop = 100;
  vi.spyOn(scroller, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, 800, 200));
  vi.spyOn(block, "getBoundingClientRect").mockImplementation(() => ({ height: 40, top: 120 + (codeWrapping() ? 160 : 0) - scroller.scrollTop, bottom: 160 + (codeWrapping() ? 160 : 0) - scroller.scrollTop } as DOMRect));
  const removed = document.createElement("div"); removed.className = "main-content";
  const staleRead = vi.spyOn(removed, "getBoundingClientRect");
  document.body.append(removed); removed.remove();
  const anchor = observe(scroller);
  try {
    changeCodeWrapping(true);
    anchor.resized();
    expect(block.getBoundingClientRect().top).toBe(20);
    expect(staleRead).not.toHaveBeenCalled();
    anchor.release();
    unregister();
    changeCodeWrapping(false);
    expect(scroller.scrollTop).toBe(260);
  } finally { unregister(); }
});
