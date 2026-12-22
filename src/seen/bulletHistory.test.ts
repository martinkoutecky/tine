import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const reportUiFailure = vi.hoisted(() => vi.fn());
const identity = vi.hoisted(() => ({ value: "0:1" }));
vi.mock("../uiFailure", () => ({ reportUiFailure }));
vi.mock("../binding", () => ({ bindingIdentity: () => identity.value }));
vi.mock("../debug", () => ({ dbg: vi.fn() }));
vi.mock("../interface/backend", () => ({ backend: () => ({}) }));
vi.mock("../document", () => ({ node: () => null, seenPageSnapshot: () => null }));
vi.mock("../inputCapability", () => ({ touchPrimary: () => false }));
vi.mock("../owned", () => ({ graphOwner: () => () => true, readOwned: () => Promise.resolve({ kind: "stale" }) }));

import { createBulletHistory, reportBlockHistoryFailure } from "./bulletHistory";

describe("the box over a bullet", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  const withHistory = (run: (history: ReturnType<typeof createBulletHistory>) => void) =>
    createRoot(dispose => {
      try { run(createBulletHistory(() => null, () => "Bullet help")); } finally { dispose(); }
    });

  it("opens after the pointer has rested 500 ms, with the hints alone when there is no date", () => withHistory(history => {
    history.enter();
    vi.advanceTimersByTime(499);
    expect(history.visible()).toBe(false);
    vi.advanceTimersByTime(1);
    expect(history.visible()).toBe(true);
    expect(history.text()).toBe("Bullet help");
  }));

  it("does not open when the pointer leaves first", () => withHistory(history => {
    history.enter();
    vi.advanceTimersByTime(300);
    expect(history.visible()).toBe(false);
    history.leave();
    vi.advanceTimersByTime(1000);
    expect(history.visible()).toBe(false);
  }));
});

describe("block history failures (GH #980)", () => {
  beforeEach(() => { reportUiFailure.mockClear(); });

  it("shows a repeated failure once per graph binding", () => {
    identity.value = "0:1";
    reportBlockHistoryFailure("a");
    reportBlockHistoryFailure("b");
    reportBlockHistoryFailure("c");
    expect(reportUiFailure).toHaveBeenCalledTimes(1);
    expect(reportUiFailure).toHaveBeenCalledWith("block-history", "a");
    identity.value = "0:2";
    reportBlockHistoryFailure("d");
    expect(reportUiFailure).toHaveBeenCalledTimes(2);
  });
});
