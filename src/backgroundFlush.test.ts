import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { resetStore, setRaw, isDirty } from "./document";
import { loadSingle } from "./document/workingSet";
import { installBackgroundFlush } from "./backgroundFlush";
import { bindTestHost, submittedPages } from "./document/host/wiring.test.support";

let hidden = false;
const handlers = new Map<string, () => void>();

beforeEach(() => { resetStore(); hidden = false; handlers.clear(); });
afterEach(() => { vi.restoreAllMocks(); });

function install(closeInFlight = () => false) {
  return installBackgroundFlush({
    endEdit: () => {},
    flushAll: () => import("./document").then((m) => m.flushAll()),
    closeInFlight,
    isHidden: () => hidden,
    addEventListener: ((name: string, fn: () => void) => { handlers.set(name, fn); }) as typeof document.addEventListener,
    removeEventListener: ((name: string) => { handlers.delete(name); }) as typeof document.removeEventListener,
  });
}

describe("background durability", () => {
  it("writes a dirty edit on hide before the debounce fires", async () => {
    const write = vi.spyOn(backend(), "pageSubmit");
    loadSingle({ name: "Hide", kind: "page", title: "Hide", pre_block: null, id: "pages/Hide.md", rev: "r1",
      blocks: [{ id: "leaf", raw: "old", collapsed: false, children: [] }] });
    await bindTestHost();
    setRaw("leaf", "new");
    expect(isDirty("Hide")).toBe(true);
    const dispose = install();
    hidden = true;
    handlers.get("visibilitychange")!();
    await vi.waitFor(() => expect(write).toHaveBeenCalledOnce());
    expect(submittedPages(write)[0].blocks[0].raw).toBe("new");
    dispose();
  });

  it("deduplicates hide/pagehide/freeze, yields to close, and unregisters", async () => {
    let finish!: (value: boolean) => void;
    const flushAll = vi.fn(() => new Promise<boolean>((resolve) => { finish = resolve; }));
    const closeInFlight = vi.fn(() => false);
    const dispose = installBackgroundFlush({
      endEdit: () => {}, flushAll, closeInFlight, isHidden: () => hidden,
      addEventListener: ((name: string, fn: () => void) => { handlers.set(name, fn); }) as typeof document.addEventListener,
      removeEventListener: ((name: string) => { handlers.delete(name); }) as typeof document.removeEventListener,
    });
    handlers.get("visibilitychange")!();
    expect(flushAll).not.toHaveBeenCalled();
    hidden = true;
    for (const name of ["visibilitychange", "pagehide", "freeze"]) handlers.get(name)!();
    expect(flushAll).toHaveBeenCalledOnce();
    finish(true);
    await Promise.resolve();
    await Promise.resolve();
    handlers.get("pagehide")!();
    expect(flushAll).toHaveBeenCalledTimes(2);
    finish(true);
    await Promise.resolve();
    await Promise.resolve();
    closeInFlight.mockReturnValue(true);
    handlers.get("pagehide")!();
    expect(flushAll).toHaveBeenCalledTimes(2);
    dispose();
    expect(handlers.size).toBe(0);
  });
});

describe("GH #622: a native picker's hide is part of the edit", () => {
  it("flushes but does not end the edit while a picker holds external activity", async () => {
    const { holdExternalActivity } = await import("./externalActivity");
    const endEdit = vi.fn();
    const flushAll = vi.fn(() => Promise.resolve(true));
    const dispose = installBackgroundFlush({
      endEdit, flushAll, closeInFlight: () => false, isHidden: () => hidden,
      addEventListener: ((name: string, fn: () => void) => { handlers.set(name, fn); }) as typeof document.addEventListener,
      removeEventListener: ((name: string) => { handlers.delete(name); }) as typeof document.removeEventListener,
    });
    const release = holdExternalActivity();
    hidden = true;
    handlers.get("visibilitychange")!();
    expect(flushAll).toHaveBeenCalledOnce();
    expect(endEdit).not.toHaveBeenCalled();
    release();
    release();
    await Promise.resolve();
    await Promise.resolve();
    handlers.get("pagehide")!();
    expect(endEdit).toHaveBeenCalledOnce();
    expect(endEdit).toHaveBeenCalledWith(false);
    expect(flushAll).toHaveBeenCalledTimes(2);
    dispose();
  });
});
