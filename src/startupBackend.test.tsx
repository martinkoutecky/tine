import { expect, it, vi } from "vitest";

const TEST_BACKEND = Symbol.for("tine.testBrowserBackend");

// A module the window imports may read the backend as it loads (blockRefCounts does), so the
// shell's installation has to load first. `backend()` asks for the test factory only while
// nothing is installed, where a real browser throws: a call here is that throw.
it("a published page installs its backend before any module reads it", async () => {
  const globals = globalThis as Record<symbol, unknown>;
  const factory = globals[TEST_BACKEND];
  const early: string[] = [];
  const meta = document.createElement("meta");
  meta.name = "tine-published"; meta.content = "quick-share:2";
  document.head.append(meta);
  document.body.innerHTML = '<div id="root"></div>';
  globals[TEST_BACKEND] = () => { early.push(new Error("read before installation").stack!); return (factory as () => unknown)(); };
  vi.resetModules();
  try {
    await import("./main");
    expect(early).toEqual([]);
    // No share link here: startup ends at the refusal, before the page is taken away.
    await vi.waitFor(() => expect(document.querySelector(".quick-share-failure")).not.toBeNull());
  } finally {
    globals[TEST_BACKEND] = factory;
    meta.remove(); document.body.replaceChildren();
  }
}, 180_000); // loads the whole window
