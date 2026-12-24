import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { ContextMenu } from "../actions/ContextMenu";
import { initParser } from "../text/parse";
import { closeContextMenu, openContextMenu } from "../ui";
import { resetStore } from "../document";
import { setDoc } from "../document/model";
import { installKeyboardInset } from "../systemInsets";
import { holdFloating } from "../actions";
import { readFileSync } from "node:fs";

// GH #1140: a menu taller than the window must scroll; GH #1056: an iOS
// keyboard hides part of the window without shrinking it.
let dispose: (() => void) | undefined;
beforeAll(async () => { await initParser(); });
afterEach(() => { closeContextMenu(); dispose?.(); dispose = undefined; resetStore(); document.body.innerHTML = ""; vi.restoreAllMocks(); });

function openMenuWithHeight(height: number) {
  setDoc({
    byId: { leaf: { id: "leaf", raw: "Leaf", collapsed: false, parent: null, page: "P", children: [] } },
    pages: [{ name: "P", kind: "page", title: "P", preBlock: null, roots: ["leaf"], format: "md", readOnly: false, guide: false }],
    feed: ["P"],
    loaded: true,
  });
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    const tall = this.classList.contains("ctx-menu") ? height : 20;
    return { x: 0, y: 0, left: 0, top: 0, right: 200, bottom: tall, width: 200, height: tall, toJSON: () => ({}) };
  });
  dispose = render(() => <ContextMenu />, document.body.appendChild(document.createElement("div")));
  openContextMenu(10, 10, "leaf");
}
const menu = () => document.querySelector<HTMLElement>(".ctx-menu")!;

it("marks a menu taller than the window as scrolling, and only that one", async () => {
  openMenuWithHeight(window.innerHeight + 200);
  await vi.waitFor(() => expect(menu().style.visibility).toBe("visible"));
  expect(menu().hasAttribute("data-tall")).toBe(true);
  closeContextMenu();
  dispose?.();
  vi.restoreAllMocks();
  openMenuWithHeight(200);
  await vi.waitFor(() => expect(menu().style.visibility).toBe("visible"));
  expect(menu().hasAttribute("data-tall")).toBe(false);
});

it("publishes what an overlaid keyboard hides, and nothing where the window shrinks or is pinch-zoomed", () => {
  const view = Object.assign(new EventTarget(), { height: 629, offsetTop: 0, scale: 1 });
  const root = document.createElement("div");
  installKeyboardInset(root, { innerHeight: 629, visualViewport: view } as unknown as Window);
  expect(root.style.getPropertyValue("--keyboard-inset")).toBe("0px");
  Object.assign(view, { height: 300, offsetTop: 29 });
  view.dispatchEvent(new Event("resize"));
  expect(root.style.getPropertyValue("--keyboard-inset")).toBe("300px");
  expect(root.style.getPropertyValue("--keyboard-top")).toBe("29px");
  view.scale = 2;
  view.dispatchEvent(new Event("resize"));
  expect(root.style.getPropertyValue("--keyboard-inset")).toBe("0px");
});

function box(rect: Partial<DOMRect>, size: { width: number; height: number }): HTMLElement {
  const el = document.body.appendChild(document.createElement("div"));
  vi.spyOn(el, "getBoundingClientRect").mockReturnValue({ left: 0, top: 0, right: 0, bottom: 0, ...rect } as DOMRect);
  Object.defineProperties(el, { offsetWidth: { value: size.width }, offsetHeight: { value: size.height } });
  return el;
}

it("lifts a popup opened at a point by its measured height, again when a keyboard takes the window", () => {
  const view = Object.assign(new EventTarget(), { width: 1024, height: 768, offsetTop: 0, offsetLeft: 0, scale: 1 });
  const before = window.visualViewport;
  Object.defineProperty(window, "visualViewport", { configurable: true, value: view });
  const popup = box({}, { width: 300, height: 400 });
  const stop = holdFloating(popup, { y: 500 });
  expect(popup.style.top).toBe("360px");
  view.height = 450;
  view.dispatchEvent(new Event("resize"));
  expect(popup.style.top).toBe("42px");
  stop();
  Object.defineProperty(window, "visualViewport", { configurable: true, value: before });
});

it("puts a list below or above its row and never across it, clamped when neither side holds it", () => {
  const low = box({ left: 50, top: 700, bottom: 730 }, { width: 200, height: 0 });
  const list = box({}, { width: 180, height: 120 });
  holdFloating(list, { anchor: low, beside: "below" })();
  expect([list.style.top, list.style.bottom, list.style.maxHeight]).toEqual(["auto", `${window.innerHeight - 700}px`, ""]);
  const middle = box({ left: 50, top: 370, bottom: 400 }, { width: 200, height: 0 });
  const long = box({}, { width: 180, height: 900 });
  holdFloating(long, { anchor: middle, beside: "below" })();
  expect(long.style.bottom).toBe(`${window.innerHeight - 370}px`);
  expect(parseInt(long.style.maxHeight)).toBeLessThanOrEqual(370);
});

it("never lays a row's list over its row, however short the window, and owns both side edges", () => {
  const before = window.innerHeight;
  const crossed: string[] = [];
  for (let height = 100; height <= 900; height += 10) {
    Object.defineProperty(window, "innerHeight", { configurable: true, value: height });
    for (const top of [0, Math.round(height / 2) - 14, height - 28]) {
      for (const natural of [40, 300, 900]) {
        const row = box({ left: 50, top, bottom: top + 28 }, { width: 200, height: 28 });
        const list = box({}, { width: 180, height: natural });
        holdFloating(list, { anchor: row, beside: "below" })();
        const clear = list.style.top === "auto"
          ? height - parseFloat(list.style.bottom) <= top : parseFloat(list.style.top) >= top + 28;
        if (!clear || list.style.right !== "auto") crossed.push(`${height} row ${top} list ${natural}`);
      }
    }
  }
  Object.defineProperty(window, "innerHeight", { configurable: true, value: before });
  expect(crossed).toEqual([]);
});

it("loads the sheet that defines the fit height in every window that loads the app's styles", () => {
  for (const entry of ["src/main.tsx", "src/capture.tsx"]) {
    const source = readFileSync(entry, "utf8");
    expect(source.indexOf('import "./styles/fitWindow.css"'), entry).toBeGreaterThan(source.indexOf('import "./styles/app.css"'));
  }
});
