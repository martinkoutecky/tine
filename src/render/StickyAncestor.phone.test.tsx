import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { Block } from "./BlockView";
import { loadSingle } from "../document/workingSet";
import { resetStore } from "../document";
import { initParser } from "../text/parse";
import type { BlockDto } from "../types";

beforeAll(() => initParser());
const screenBefore = window.screen;
afterEach(() => {
  resetStore(); document.body.replaceChildren(); vi.unstubAllGlobals();
  Object.defineProperty(window, "screen", { configurable: true, value: screenBefore });
});

// jsdom has no layout: the observer's answers are given by hand. scripts/shot-panes-and-sidebars.mjs
// shows the same in a real browser.
const observers: { cb: IntersectionObserverCallback; targets: Element[] }[] = [];
function stubObserver() {
  observers.length = 0;
  vi.stubGlobal("IntersectionObserver", class {
    targets: Element[] = [];
    constructor(public cb: IntersectionObserverCallback) { observers.push(this); }
    observe(el: Element) { this.targets.push(el); }
    unobserve() {}
    disconnect() { this.targets = []; }
  });
}
/** Scroll position: `block`'s own row is above the pins' slots; `reaches` says whether its subtree still is under them. */
function scrolled(id: string, reaches = true) {
  const block = document.querySelector(`.ls-block[data-block-id="${id}"]`)!;
  for (const observer of observers) {
    if (!observer.targets.some(t => t === block || t.parentElement === block)) continue;
    observer.cb(observer.targets.map(target => ({
      target, isIntersecting: target === block && reaches,
      boundingClientRect: { bottom: 0 } as DOMRectReadOnly, rootBounds: { top: 100 } as DOMRectReadOnly,
    }) as IntersectionObserverEntry), null as never);
  }
}
const shown = () => [...document.querySelectorAll<HTMLElement>(".sticky-ancestor")]
  .filter(pin => !pin.querySelector("button")!.hidden)
  .map(pin => [pin.dataset.stickyBlock, pin.style.top.replace(/.*\+ (\d+px)\)/, "$1")]);

function mountChain(phone: boolean) {
  stubObserver();
  vi.stubGlobal("matchMedia", (query: string) => ({ matches: phone && query === "(pointer: coarse)", addEventListener() {}, removeEventListener() {} }));
  Object.defineProperty(window, "screen", { configurable: true, value: phone ? { width: 390, height: 844 } : { width: 1280, height: 800 } });
  let block: BlockDto = { id: "leaf", raw: "leaf", collapsed: false, children: [] };
  for (let depth = 4; depth >= 0; depth--) block = { id: `p${depth}`, raw: `p${depth}`, collapsed: false, children: [block] };
  loadSingle({ name: "Deep", title: "Deep", kind: "page", pre_block: null, blocks: [block] });
  const root = document.createElement("div"); root.className = "main-content"; document.body.append(root);
  return render(() => <Block id="p0" />, root);
}

it("on a phone only the three nearest parents stay at the top, in the top three rows (GH #1128)", async () => {
  const dispose = mountChain(true);
  for (let d = 0; d < 5; d++) scrolled(`p${d}`);
  expect(shown()).toEqual([["p2", "0px"], ["p3", "30px"], ["p4", "60px"]]);
  // The innermost subtree has scrolled away: the next one out comes back.
  scrolled("p4", false);
  expect(shown()).toEqual([["p1", "0px"], ["p2", "30px"], ["p3", "60px"], ["p4", expect.any(String)]]);
  dispose();
});

it("elsewhere every parent stays, each in its own row (GH #643)", () => {
  const dispose = mountChain(false);
  for (let d = 0; d < 5; d++) scrolled(`p${d}`);
  expect(shown()).toEqual([["p0", "0px"], ["p1", "30px"], ["p2", "60px"], ["p3", "90px"], ["p4", "120px"]]);
  dispose();
});
