// GH #1065, #1097, #1142, #619: popups stand in the visible part of the window, against what they belong to.
// jsdom has no layout, so the rectangles here are made up; `scripts/check-floating-boxes.mjs` looks at the real ones.
import { readFileSync } from "node:fs";
import { createRoot } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FloatingBox, placeBeside } from "../actions/FloatingBox";
import { EditorAutocomplete } from "../editor/EditorAutocomplete";
import { selectionToolbarPlacement } from "../editor/selectionToolbarPlacement";
import { ClockBadge } from "../render/blockParts";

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

describe("a box beside its control", () => {
  const window = { top: 0, bottom: 480 };
  it("stays below when it fits there", () => expect(placeBeside({ top: 100, bottom: 130 }, 280, window, 2)).toEqual({ side: "below", room: 342 }));
  it("goes above when it only fits there", () => expect(placeBeside({ top: 400, bottom: 430 }, 280, window, 2)).toEqual({ side: "above", room: 392 }));
  it("takes the larger side and scrolls inside when it fits on neither (GH #1065)", () =>
    expect(placeBeside({ top: 240, bottom: 270 }, 280, { top: 0, bottom: 422 }, 2)).toEqual({ side: "above", room: 232 }));
  it("covers its control when neither side holds two rows", () =>
    expect(placeBeside({ top: 60, bottom: 90 }, 280, { top: 0, bottom: 140 }, 2)).toEqual({ side: "across", room: 128 }));
  it("does not change sides while it follows its control and has room there", () => {
    expect(placeBeside({ top: 300, bottom: 330 }, 100, window, 2, "below", "above").side).toBe("above");
    expect(placeBeside({ top: 100, bottom: 130 }, 280, window, 2, "below", "above").side).toBe("below");
  });
});

describe("completion list (GH #1065)", () => {
  it("stays between the top bar and the editing toolbar, scrolling inside", () => {
    view(390, 480);
    add("topbar", rect(0, 0, 390, 48));
    // The editing dock is up, at 422: the page, which fixed boxes are placed in, ends 8 px above it.
    document.documentElement.setAttribute("data-mobile-editing-dock", "");
    document.body.getBoundingClientRect = () => rect(0, 0, 390, 414);
    const dispose = render(() => <EditorAutocomplete items={[{ label: "one" }]} index={0} id="list" dismiss={() => {}} select={() => {}}
      blockState={null} retry={() => {}} at={() => ({ left: 34, top: 240, bottom: 270 })} />, add("host", rect(0, 0, 390, 480)));
    const { left, bottom, maxHeight } = document.querySelector<HTMLElement>(".autocomplete")!.style;
    // Over the caret's line: 240 - 48 = 192 px of room, less the gaps.
    expect({ left, bottom, maxHeight }).toEqual({ left: "34px", bottom: "178px", maxHeight: "182px" });
    dispose();
    document.documentElement.removeAttribute("data-mobile-editing-dock");
    delete (document.body as { getBoundingClientRect?: unknown }).getBoundingClientRect;
  });
});

describe("hover tooltip (GH #1097)", () => {
  it("goes out of sight with its badge, and comes back with it", () => {
    view(1000, 600);
    const host = add("host", rect(0, 0, 1000, 600));
    const dispose = render(() => <ClockBadge info={{ summary: "1m", seconds: 60, rows: [] }} />, host);
    const badge = place(host.querySelector<HTMLElement>(".clock-badge")!, rect(100, 150, 60, 18));
    badge.focus();
    const tip = document.querySelector<HTMLElement>(".clock-tooltip")!;
    expect(host.contains(tip)).toBe(false);
    expect([tip.style.visibility, tip.style.top]).toEqual(["", "174px"]);
    place(badge, rect(100, -900, 60, 18));
    window.dispatchEvent(new Event("scroll"));
    expect(tip.style.visibility).toBe("hidden");
    place(badge, rect(100, 130, 60, 18));
    window.dispatchEvent(new Event("scroll"));
    expect([tip.style.visibility, tip.style.top]).toEqual(["", "154px"]);
    dispose();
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
      expect(placement.at()).toEqual({ left: 900, right: 900, top: 152, bottom: 176, ceiling: 48 });
      dispose();
    });
  });
});

describe("a box and the block that made it (GH #619)", () => {
  it("keeps every press, key and right-click in it from that block, and runs its own handlers", () => {
    const seen: string[] = [], root = add("root", rect(0, 0, 100, 100));
    const dispose = render(() => (
      <div onMouseDown={() => seen.push("mousedown")} onClick={() => seen.push("click")} onKeyDown={() => seen.push("keydown")}
        onContextMenu={() => seen.push("contextmenu")}>
        <FloatingBox id="made" veilClass={null} at={{ x: 5, y: 5 }} class="made"><button type="button" onClick={() => seen.push("own")}>x</button></FloatingBox>
      </div>), root);
    const button = document.querySelector(".made button")!;
    expect(root.contains(button)).toBe(false);
    for (const type of ["mousedown", "click", "contextmenu"]) button.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true }));
    button.dispatchEvent(new KeyboardEvent("keydown", { key: "a", bubbles: true, cancelable: true }));
    expect(seen).toEqual(["own"]);
    dispose();
  });
});

describe("query sheet list rows never shrink (GH #619)", () => {
  const css = readFileSync("src/styles/query.css", "utf8");
  const rule = (selector: string) => {
    const at = css.indexOf(`\n${selector} {`);
    expect(at, `${selector} rule exists`).toBeGreaterThanOrEqual(0);
    return css.slice(at, css.indexOf("}", at));
  };
  it("a vocabulary row is a fixed-height, non-shrinking slot", () => {
    const row = rule(".qs-vocab-row");
    expect(row).toMatch(/flex:\s*none/);
    expect(row).toMatch(/height:\s*48px/);
  });
  it("direct children of a popover column do not shrink", () => {
    expect(css).toMatch(/\.qs-menu > \*\s*{[^}]*flex:\s*none/);
    expect(css).toMatch(/\.qs-options > \*\s*{[^}]*flex:\s*none/);
  });
});
