import { afterEach, describe, expect, it, vi } from "vitest";
import { createEffect, createRoot } from "solid-js";
import { installMainViewportLayout, isSinglePaneShell, isTabletViewport, mobileDrawerMode, pdfTakesOverPane, settingsPhoneLayout, tabStripFits } from "./navigation/viewportClass";
import { touchCapable, touchGestures, touchPrimary } from "./inputCapability";
import { mainWindow } from "./windowRealm";

function stubMedia(matches: Record<string, boolean>) {
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: matches[query] ?? false,
    addEventListener: () => {},
    removeEventListener: () => {},
  }));
}
function stubViewport(width: number, height: number) {
  vi.stubGlobal("innerWidth", width);
  vi.stubGlobal("innerHeight", height);
}

afterEach(() => {
  vi.unstubAllGlobals();
  delete globalThis.__TINE_E2E_TOUCH_GESTURES__;
});

it("classifies shell and Settings layouts across the viewport boundaries", () => {
  let width = 320, coarse = false;
  const listeners = new Map<string, () => void>();
  vi.stubGlobal("matchMedia", (query: string) => ({
    get matches() {
      const maximum = /max-width:\s*(\d+)px/.exec(query);
      return (!maximum || width <= Number(maximum[1])) && (!query.includes("pointer: coarse") || coarse);
    },
    addEventListener: (type: string, notify: () => void) => {
      if (type === "change") listeners.set(query, notify);
    },
    removeEventListener: (type: string, notify: () => void) => {
      if (type === "change" && listeners.get(query) === notify) listeners.delete(query);
    },
  }));
  const listen = vi.fn<(type: string, notify: () => void) => void>();
  const unlisten = vi.fn();
  vi.stubGlobal("addEventListener", listen);
  vi.stubGlobal("removeEventListener", unlisten);
  const disposeViewport = installMainViewportLayout();
  const { phone, disposeSettings } = createRoot(disposeSettings => ({
    phone: settingsPhoneLayout(mainWindow), disposeSettings,
  }));
  let disposeSplitRead: (() => void) | undefined;
  const rows = [
    // Width, drawer, Settings on coarse input, tablet room at height 900.
    [320, true, true, false], [479, true, true, false], [480, true, true, false],
    [480.5, true, false, false], [481, true, false, false], [639, true, false, false],
    [639.5, false, false, false], [640, false, false, false], [641, false, false, false],
    [699, false, false, false], [700, false, false, true], [701, false, false, true],
    [1024, false, false, true], [1200, false, false, true],
  ] as const;
  try {
    expect([...listeners.keys()]).toEqual(["(max-width: 639px)", "(max-width: 480px) and (pointer: coarse)"]);
    for (const [w, drawer, phoneOnCoarse, tabletAt900] of rows) {
      for (const height of [400, 900]) {
        for (const pointer of [false, true]) {
          width = w; coarse = pointer;
          stubViewport(width, height);
          for (const [query, notify] of listeners) if (query.startsWith("(max-width")) notify();
          const tablet = height === 900 && tabletAt900;
          const single = coarse && !tablet;
          expect([isTabletViewport(), mobileDrawerMode(), tabStripFits(), isSinglePaneShell(), pdfTakesOverPane(), phone()],
            `${width}×${height}, coarse=${coarse}`).toEqual([tablet, drawer, !drawer, single, single || drawer, coarse && phoneOnCoarse]);
        }
      }
    }
    for (const [w, h, tablet] of [[820, 1180, true], [1180, 820, true], [744, 1133, true], [430, 932, false], [932, 430, false]] as const) {
      expect(isTabletViewport(w, h)).toBe(tablet);
    }
    const seen: boolean[] = [];
    disposeSplitRead = createRoot(dispose => {
      createEffect(() => { seen.push(isSinglePaneShell()); });
      return dispose;
    });
    expect(listen).toHaveBeenCalledWith("resize", expect.any(Function));
    stubViewport(1200, 400);
    listen.mock.calls[0]![1]();
    expect(seen).toEqual([false, true]);
  } finally {
    disposeSettings();
    disposeSplitRead?.();
    disposeViewport();
  }
  expect([...listeners.keys()].filter(query => query.startsWith("(max-width"))).toEqual([]);
  expect(unlisten).toHaveBeenCalledWith(...listen.mock.calls[0]!);
});

it("uses the roomy layout when matchMedia is unavailable", () => {
  vi.stubGlobal("matchMedia", undefined);
  stubViewport(390, 844);
  createRoot(dispose => {
    expect(settingsPhoneLayout(mainWindow)()).toBe(false);
    dispose();
  });
  expect(isSinglePaneShell()).toBe(false);
  expect(tabStripFits()).toBe(true);
});

describe("input capability", () => {
  it("asks the media features, per call", () => {
    stubMedia({ "(pointer: coarse)": true, "(any-pointer: coarse)": true });
    expect(touchPrimary()).toBe(true);
    expect(touchCapable()).toBe(true);
    stubMedia({ "(pointer: coarse)": false, "(any-pointer: coarse)": true });
    expect(touchPrimary()).toBe(false); // a touchscreen laptop
    expect(touchCapable()).toBe(true);
    expect(touchGestures()).toBe(true);
    stubMedia({});
    expect(touchGestures()).toBe(false);
  });
  it("lets only the E2E harness force touch gestures on a desktop process", () => {
    stubMedia({});
    globalThis.__TINE_E2E_TOUCH_GESTURES__ = "ios";
    expect(touchGestures()).toBe(true);
    expect(touchPrimary()).toBe(false);
  });
  it("re-runs a computation when the answer changes", async () => {
    vi.resetModules();
    let fire: () => void = () => {};
    let coarse = false;
    vi.stubGlobal("matchMedia", (query: string) => ({
      get matches() { return query === "(pointer: coarse)" && coarse; },
      addEventListener: (_: string, listener: () => void) => { fire = listener; },
      removeEventListener: () => {},
    }));
    const { touchPrimary: fresh } = await import("./inputCapability");
    const { createEffect } = await import("solid-js");
    const seen: boolean[] = [];
    const dispose = createRoot((d) => { createEffect(() => { seen.push(fresh()); }); return d; });
    expect(seen).toEqual([false]);
    coarse = true;
    fire();
    expect(seen).toEqual([false, true]);
    dispose();
  });
});
