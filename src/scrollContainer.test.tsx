import { afterEach, expect, it, vi } from "vitest";
import { cachedScrollContainer, scrollContainer } from "./navigation/scrollContainer";
import { resetNearObserverForTests } from "./lazyObserve";
import { createRoot } from "solid-js";
import { reservedGroupHeight } from "./reservedGroupHeight";

afterEach(() => { resetNearObserverForTests(); vi.unstubAllGlobals(); vi.restoreAllMocks(); document.body.innerHTML = ""; });

it("reuses root style resolution across sibling registrations and resolves a moved host again", () => {
  const root = document.createElement("div"), pane = document.createElement("div"), other = document.createElement("div");
  root.style.overflowY = other.style.overflowY = "auto";
  root.append(pane); document.body.append(root, other);
  const style = vi.spyOn(window, "getComputedStyle");
  for (let i = 0; i < 50; i++) {
    const host = document.createElement("div"); pane.append(host);
    expect(cachedScrollContainer(host)).toBe(root);
  }
  expect(style).toHaveBeenCalledTimes(2);
  other.append(pane);
  expect(cachedScrollContainer(pane.firstElementChild!)).toBe(other);
});

it("remembers delivered group sizes without any cleanup layout reads", () => {
  let deliver!: ResizeObserverCallback;
  vi.stubGlobal("ResizeObserver", class {
    constructor(callback: ResizeObserverCallback) { deliver = callback; }
    observe() {} unobserve() {} disconnect() {}
  });
  const disposers: (() => void)[] = [], hosts: HTMLElement[] = [];
  for (let i = 0; i < 50; i++) {
    const host = document.createElement("div"); document.body.append(host); hosts.push(host);
    createRoot(dispose => { disposers.push(dispose); reservedGroupHeight(() => `cleanup-${i}`, () => host, () => true); });
  }
  deliver(hosts.map(target => ({ target, borderBoxSize: [{ blockSize: 288 }] })) as unknown as ResizeObserverEntry[], {} as ResizeObserver);
  const reads = vi.spyOn(Element.prototype, "getBoundingClientRect");
  disposers.forEach(dispose => dispose());
  expect(reads).not.toHaveBeenCalled();
});

it("uses the nearest vertical scroller, including nested and horizontal-only containers", () => {
  const outer = document.createElement("div"), horizontal = document.createElement("div"), inner = document.createElement("div");
  outer.style.overflowY = "auto";
  horizontal.style.overflowX = "auto";
  outer.append(horizontal); horizontal.append(inner); document.body.append(outer);
  expect(scrollContainer(inner)).toBe(outer);
  horizontal.style.overflowY = "scroll";
  expect(scrollContainer(inner)).toBe(horizontal);
});
