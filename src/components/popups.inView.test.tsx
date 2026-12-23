// GH #1065, #1097, #1142: popups stand in the visible part of the window, against what they belong to.
// jsdom has no layout, so the rectangles here are made up; they pin the arithmetic and the wiring.
import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import { completionStyle } from "../editor/EditorAutocomplete";
import { selectionToolbarPlacement } from "../editor/selectionToolbarPlacement";
import { fitTooltip } from "../render/popoverFit";

const rect = (left: number, top: number, width: number, height: number) => new DOMRect(left, top, width, height);
const place = (el: HTMLElement, box: DOMRect) => {
  vi.spyOn(el, "getBoundingClientRect").mockReturnValue(box);
  return el;
};
function add(className: string, box: DOMRect, parent: HTMLElement = document.body) {
  const el = document.createElement("div");
  el.className = className;
  parent.appendChild(el);
  return place(el, box);
}
function view(width: number, height: number) {
  vi.stubGlobal("innerWidth", width);
  vi.stubGlobal("innerHeight", height);
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

describe("completion popup (GH #1065)", () => {
  it("stays between the top bar and the editing toolbar, scrolling inside", () => {
    view(390, 480);
    add("topbar", rect(0, 0, 390, 48));
    add("mobile-keyboard-toolbar", rect(0, 422, 390, 58));
    const editor = add("block-editor", rect(34, 240, 340, 30));
    const style = completionStyle(editor, { left: 34, top: 240, bottom: 270 }, undefined, false);
    // Above the caret line: 240 - 48 = 192px of room, less the gaps.
    expect(style).toEqual({ left: "34px", bottom: "242px", "max-height": "min(280px, 186px)" });
  });

  it("stands as before where there is room below, and near the right edge", () => {
    view(1280, 800);
    const editor = add("block-editor", rect(1200, 100, 80, 30));
    expect(completionStyle(editor, { left: 1200, top: 100, bottom: 130 }, undefined, false))
      .toMatchObject({ left: "1032px", top: "132px" });
  });

  it("does not clamp in quick capture, whose window grows to fit", () => {
    view(640, 120);
    const editor = add("block-editor", rect(20, 20, 600, 30));
    expect(completionStyle(editor, { left: 20, top: 20, bottom: 50 }, undefined, true))
      .toEqual({ left: "20px", top: "52px" });
  });
});

describe("hover tooltip (GH #1097)", () => {
  function tooltip(anchor: DOMRect, width: number, height: number) {
    const bullet = add("bullet-container", anchor);
    const tip = add("bullet-tooltip", rect(0, 0, width, height), bullet);
    Object.defineProperty(tip, "offsetWidth", { value: width });
    Object.defineProperty(tip, "offsetHeight", { value: height });
    fitTooltip(tip);
    return tip.style;
  }

  it("is kept inside the window from a sidebar at its edge", () => {
    view(1000, 600);
    const style = tooltip(rect(900, 150, 16, 16), 400, 60);
    expect([style.position, style.left, style.top]).toEqual(["fixed", "592px", "172px"]);
  });

  it("goes above its bullet at the bottom edge", () => {
    view(1000, 600);
    const style = tooltip(rect(100, 560, 16, 16), 400, 60);
    expect([style.top, style.bottom]).toEqual(["auto", "46px"]);
  });
});

describe("selection toolbar (GH #1142)", () => {
  it("starts where the selection starts, not at the editor's left edge", () => {
    view(1600, 800);
    const pane = add("main-content", rect(250, 48, 1350, 752));
    const editor = add("block-editor", rect(600, 150, 680, 30), pane);
    createRoot((dispose) => {
      const placement = selectionToolbarPlacement(() => editor, () => true,
        () => ({ first: { left: 900, top: 152, bottom: 176 }, last: { left: 990, top: 152, bottom: 176 } }));
      const toolbar = add("sel-toolbar", rect(0, 0, 240, 32));
      placement.toolbar(toolbar as HTMLDivElement);
      placement.position();
      expect(toolbar.style.left).toBe("900px");
      expect(toolbar.style.top).toBe("116px");
      dispose();
    });
  });
});
