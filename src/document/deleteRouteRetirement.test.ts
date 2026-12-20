import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { createComputed, createRoot } from "solid-js";
import { initParser } from "../render/parse";
import { backend } from "../interface/backend";
import { deletePage, pageByName, resetStore } from ".";
import { loadSingle } from "./workingSet";
import { paneRouter, removePageTargetAcrossPanes, resetPaneLayoutToSingle } from "../navigation/panes";
import { bindTestHost } from "./host/wiring.test.support";
import { setToasts, toasts } from "../toasts";
import { renderEnglish } from "../i18n";
import { setDoc } from "./model";

// GH #376 (master 950ca6ccb): deleting the open page on Android passed through
// a black frame. The page left the working set first and its pane route was
// retired a promise turn later, so the pane rendered a route that named a page
// that no longer existed. Route retirement now runs inside the durable delete,
// before the page is purged.
beforeAll(() => initParser());

beforeEach(async () => {
  resetStore();
  resetPaneLayoutToSingle({
    tabs: [{ history: [{ kind: "journals" }, { kind: "page", name: "Doomed", pageKind: "page" }], pos: 1, pinned: false }],
    activeIndex: 0,
  });
  loadSingle({
    name: "Doomed", kind: "page", title: "Doomed", pre_block: null,
    blocks: [{ id: "d1", raw: "about to go", collapsed: false, children: [] }],
  });
  await bindTestHost();
});
afterEach(() => {
  resetStore();
  vi.restoreAllMocks();
});

describe("page delete retires routes before purging the page (GH #376)", () => {
  it("GH #687: returns the known storage failure to the caller without retiring the page", async () => {
    vi.spyOn(backend(), "pageDelete").mockRejectedValue(new Error("Storage permission denied"));
    const why = vi.fn();
    const retire = vi.fn();
    expect(await deletePage("Doomed", "page", undefined, retire, why)).toBe(false);
    expect(why).toHaveBeenCalled();
    expect(JSON.stringify(why.mock.calls)).toContain("Storage permission denied");
    expect(retire).not.toHaveBeenCalled();
    expect(pageByName("Doomed")).toBeDefined();
  });

  it.each([
    ["pending", "once its file can be written"],
    ["uncertain", "couldn't confirm"],
    ["superseded", "changed by a later edit"],
    ["read-only", "read-only"],
    ["no-owner-lock", "owner lock"],
    ["refused", "without providing a reason"],
  ] as const)("GH #687: passes the known %s result to the menu without another toast", async (operation, says) => {
    setToasts([]);
    vi.spyOn(backend(), "pageDelete").mockResolvedValueOnce(operation);
    const why = vi.fn();
    expect(await deletePage("Doomed", "page", undefined, undefined, why)).toBe(false);
    expect(renderEnglish(why.mock.calls[0][0])).toContain(says);
    expect(toasts()).toHaveLength(0);
    expect(pageByName("Doomed")).toBeDefined();
  });

  it("GH #687: names stale-target refusals before reaching storage and delegates read-only to storage", async () => {
    const remove = vi.spyOn(backend(), "pageDelete").mockResolvedValue("read-only");
    const why = vi.fn();
    expect(await deletePage("Doomed", "page", "pages/other.md", undefined, why)).toBe(false);
    expect(renderEnglish(why.mock.calls[0][0])).toContain("target changed");
    expect(remove).not.toHaveBeenCalled();
    why.mockClear();
    setDoc("pages", 0, "readOnly", true);
    expect(await deletePage("Doomed", "page", undefined, undefined, why)).toBe(false);
    expect(remove).toHaveBeenCalledTimes(1);
    expect(renderEnglish(why.mock.calls[0][0])).toContain("read-only");
  });
  it("never shows a pane route that names a page already purged", async () => {
    const remove = vi.spyOn(backend(), "pageDelete").mockResolvedValue("applied");
    const orphanedFrames: string[] = [];
    const dispose = createRoot((dispose) => {
      createComputed(() => {
        const route = paneRouter("main").route();
        if (route.kind === "page" && route.name === "Doomed" && !pageByName("Doomed")) {
          orphanedFrames.push("route names a purged page");
        }
      });
      return dispose;
    });
    try {
      const target = fromRow({ name: "Doomed", pageKind: "page" });
      // Exactly what the page menu's Delete action does.
      const ok = await deletePage("Doomed", "page", undefined, () => removePageTargetAcrossPanes(target));
      if (ok) removePageTargetAcrossPanes(target); // idempotent; the pre-fix menu did only this
      expect(ok).toBe(true);
      expect(remove).toHaveBeenCalledOnce();
      expect(pageByName("Doomed")).toBeUndefined();
      expect(paneRouter("main").route().kind).toBe("journals");
      expect(orphanedFrames).toEqual([]);
    } finally {
      dispose();
      remove.mockRestore();
    }
  });

  it("does not retire routes when the disk delete fails, and survives a throwing retirement", async () => {
    const refused = vi.spyOn(backend(), "pageDelete").mockResolvedValueOnce("refused");
    const retire = vi.fn();
    expect(await deletePage("Doomed", "page", undefined, retire)).toBe(false);
    expect(retire).not.toHaveBeenCalled();
    expect(pageByName("Doomed")).toBeDefined();
    refused.mockRestore();

    const failing = vi.spyOn(backend(), "pageDelete").mockRejectedValue(new Error("disk"));
    expect(await deletePage("Doomed", "page", undefined, retire)).toBe(false);
    expect(retire).not.toHaveBeenCalled();
    expect(pageByName("Doomed")).toBeDefined();
    failing.mockRestore();

    const ok = vi.spyOn(backend(), "pageDelete").mockResolvedValue("applied");
    expect(await deletePage("Doomed", "page", undefined, () => { throw new Error("ui"); })).toBe(true);
    expect(pageByName("Doomed")).toBeUndefined();
    ok.mockRestore();
  });

  // Finding B: the host answers a delete only once it published. A deletion
  // that is unwritten, unconfirmed or superseded keeps the page and says why;
  // it never reads as done (the file may still be there) or as silent.
  it.each([
    ["pending", "once its file can be written"],
    ["uncertain", "couldn't confirm"],
    ["superseded", "changed by a later edit"],
  ] as const)("keeps the page and explains a %s delete", async (operation, says) => {
    setToasts([]);
    const remove = vi.spyOn(backend(), "pageDelete").mockResolvedValueOnce(operation);
    const retire = vi.fn();
    expect(await deletePage("Doomed", "page", undefined, retire)).toBe(false);
    expect(remove).toHaveBeenCalledOnce();
    expect(retire).not.toHaveBeenCalled();
    expect(pageByName("Doomed")).toBeDefined();
    expect(toasts().map((toast) => toast.message).join("\n")).toContain(says);
  });
});
import { fromRow } from "../names";
