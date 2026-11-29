import { afterEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import {
  MAIN_PANE_MIN,
  RIGHT_MAX_WINDOW_FRACTION,
  RIGHT_MIN,
  adjustSidebarWidth,
  commitSidebarWidth,
  resizeSidebar,
  rightSidebarMaxWidth,
  rightSidebarWidth,
  setLeftSidebarReserve,
  setRightSidebarWidth,
} from "./sidebarSizing";

afterEach(() => {
  setLeftSidebarReserve(0);
  setRightSidebarWidth(360);
  vi.unstubAllGlobals();
});

// GH #521: OG caps its right sidebar at 70% of the window (og-1.0.0
// components/right_sidebar.cljs sidebar-resizer, max-ratio 0.7). Tine's old fixed 800px
// cap left a 2560px-wide window mostly unused. The new bound is 70% of the window,
// never leaving the main pane (beside an open left sidebar) under 360px.
describe("right sidebar maximum width (GH #521)", () => {
  it("is 70% of a wide window, far beyond the old 800px cap", () => {
    expect(RIGHT_MAX_WINDOW_FRACTION).toBe(0.7);
    expect(rightSidebarMaxWidth(2560, 0)).toBe(1792);
    expect(rightSidebarMaxWidth(1920, 0)).toBe(1344);
  });

  it("keeps the main pane at least 360px wide beside the left sidebar", () => {
    expect(MAIN_PANE_MIN).toBe(360);
    for (const [windowWidth, reserved] of [[1280, 246], [1100, 0], [900, 300], [1920, 500]]) {
      const max = rightSidebarMaxWidth(windowWidth, reserved);
      expect(windowWidth - reserved - max).toBeGreaterThanOrEqual(MAIN_PANE_MIN);
    }
    expect(rightSidebarMaxWidth(1280, 246)).toBe(674);
    expect(rightSidebarMaxWidth(1280, 0)).toBe(896);
  });

  it("never drops below the minimum on a small window", () => {
    expect(rightSidebarMaxWidth(500, 246)).toBe(RIGHT_MIN);
  });

  it("pointer resizing clamps to it and keyboard resizing follows", () => {
    setLeftSidebarReserve(246);
    resizeSidebar("right", 5000, 1280);
    expect(rightSidebarWidth()).toBe(674);
    resizeSidebar("right", 100, 1280);
    expect(rightSidebarWidth()).toBe(RIGHT_MIN);
    setRightSidebarWidth(660);
    // 660 + 48 would pass 674 on a 1280 window; the shared clamp stops it at the bound.
    resizeSidebar("right", rightSidebarWidth() + 48, 1280);
    expect(rightSidebarWidth()).toBe(674);
    setRightSidebarWidth(1000);
    adjustSidebarWidth("right", true); // default test window: no throw, still a number >= min
    expect(rightSidebarWidth()).toBeGreaterThanOrEqual(RIGHT_MIN);
  });

  it("a width dragged past 4096px in a 7680px window stays on release and after a restart", async () => {
    const store = new Map<string, string>();
    vi.stubGlobal("localStorage", { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) });
    vi.stubGlobal("innerWidth", 7680);
    for (const [drag, kept] of [[5000, 5000], [6000, 5376]]) {
      resizeSidebar("right", drag);
      commitSidebarWidth("right");
      expect(rightSidebarWidth()).toBe(kept);
    }
    adjustSidebarWidth("right", false);
    adjustSidebarWidth("right", true);
    expect(rightSidebarWidth()).toBe(5376);
    vi.resetModules();
    vi.stubGlobal("innerWidth", 1000); // a narrow launch window keeps the stored width; CSS caps the display
    expect((await import("./sidebarSizing")).rightSidebarWidth()).toBe(5376);
  });

  it("the stylesheet guard for a stale wide stored width uses the same bounds", () => {
    const css = readFileSync("src/styles/app.css", "utf8");
    const rule = /\n\.right-sidebar \{([^}]*)\}/.exec(css)?.[1] ?? "";
    // Viewport lengths divide by the interface zoom (GH #826); that is 1 on desktop.
    const vw = "calc(100vw / var(--interface-zoom, 1))";
    expect(rule).toContain(`max-width: min(calc(${RIGHT_MAX_WINDOW_FRACTION * 100}vw / var(--interface-zoom, 1)), calc(${vw} - ${MAIN_PANE_MIN}px))`);
  });
});
