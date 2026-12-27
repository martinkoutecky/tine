// A close of the graph window asks the Quick Capture window, which is not asked to close itself, what it could not
// keep. What that window answers: capture.typedText.test.tsx.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { safeClose } from "./App";
import { backend } from "./interface/backend";
import { closeUnsavedRecovery } from "./unsavedRecovery";

const h = vi.hoisted(() => ({ listeners: new Map<string, (event: { payload: unknown }) => void>(), titles: undefined as string[] | undefined, asked: 0 }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, run: never) => { h.listeners.set(name, run); return () => h.listeners.delete(name); },
  emitTo: async (target: string, event: string, payload: unknown) => {
    expect([target, event, payload]).toEqual(["capture", "capture-request-unsaved", { target: "main" }]);
    h.asked++;
    if (h.titles) h.listeners.get("capture-unsaved")!({ payload: { titles: h.titles } });
  },
}));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ label: "main" }) }));
vi.mock("./interface", async (original) => ({ ...await original<typeof import("./interface")>(), isTauri: () => true }));

beforeEach(() => { h.asked = 0; h.titles = undefined; });
afterEach(() => { safeClose.reset(); closeUnsavedRecovery(); vi.useRealTimers(); vi.restoreAllMocks(); });

it("a capture that could not be written holds the close, by name", async () => {
  vi.spyOn(backend(), "captureAnswers").mockResolvedValue(true);
  const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(false);
  h.titles = ["A page to be"];
  expect(await safeClose.prepare()).toBe("rejected");
  expect(confirm).toHaveBeenCalledTimes(1);
  expect(confirm.mock.calls[0][0]).toContain("A page to be");
  safeClose.reset();
  h.titles = [];
  expect(await safeClose.prepare()).toBe("accepted");
  expect(confirm).toHaveBeenCalledTimes(1);
});

it("without a Quick Capture window that runs, the close asks nobody", async () => {
  vi.spyOn(backend(), "captureAnswers").mockResolvedValue(false);
  expect(await safeClose.prepare()).toBe("accepted");
  expect(h.asked).toBe(0);
});

it("a Quick Capture window that does not answer counts as one that could not keep its text", async () => {
  vi.spyOn(backend(), "captureAnswers").mockResolvedValue(true);
  const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(false);
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  const close = safeClose.prepare();
  await vi.waitFor(async () => { await vi.advanceTimersByTimeAsync(1000); expect(confirm).toHaveBeenCalledTimes(1); });
  expect(await close).toBe("rejected");
});
