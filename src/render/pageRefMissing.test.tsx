import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { installPageIndex, resetPageIndex, refreshPageIndex } from "../pageIndex";
import { bumpPageInventoryRev } from "../graphSession";
import type { Served } from "../types";
import type { PageInventoryWire, ResolvedWire } from "../interface/ipc.gen";
import { PageRef } from "./inline";
import { initParser } from "../text/parse";
import { open } from "../navigation";
vi.mock("../navigation", async (original) => ({ ...await original<typeof import("../navigation")>(), open: vi.fn() }));
beforeAll(() => initParser());
afterEach(() => { resetPageIndex(); vi.restoreAllMocks(); document.body.replaceChildren(); });

it("missing refs (never tags) restyle on alias/create/delete inventory changes without per-link IPC (I-12/I-25)", async () => {
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(1);
  const absent: ResolvedWire = { kind: "absent", id: "pages/New.md" };
  const existing: ResolvedWire = { kind: "existing", id: "pages/filename.md", others: [] };
  const inventory = (rev: number, target: ResolvedWire): Served<PageInventoryWire> => ({ rev: String(rev), answer: { unreadable: [], entries: [
    { key: "new", name: "New", is_journal: false, day: null, target },
    { key: "café", name: "Café", is_journal: false, day: null, target: existing },
  ] } });
  const read = vi.spyOn(backend(), "pageInventory").mockResolvedValue(inventory(1, absent));
  installPageIndex();
  await refreshPageIndex();
  await new Promise((resolve) => setTimeout(resolve, 0));
  const calls = read.mock.calls.length;
  const host = document.createElement("div"); document.body.appendChild(host);
  const dispose = render(() => <><PageRef origin="written" name="New" /><PageRef origin="written" name="New" tag />
    <PageRef origin="written" name="CAFÉ" alias="label" /><PageRef origin="written" name="Tine-guide/Tine Guide" /></>, host);
  try {
    const links = host.querySelectorAll("a");
    await vi.waitFor(() => expect(links[0].hasAttribute("data-missing-page")).toBe(true));
    expect(links[1].hasAttribute("data-missing-page")).toBe(false);
    expect(links[2].hasAttribute("data-missing-page")).toBe(false);
    expect(links[3].hasAttribute("data-missing-page")).toBe(false);
    expect(read).toHaveBeenCalledTimes(calls);
    links[0].dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    expect(open).toHaveBeenCalledWith({ name: "New", pageKind: "page" }, "here", expect.anything());
    links[1].dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    expect(open).toHaveBeenCalledTimes(2);
    for (const [rev, target, missing] of [
      [2, { kind: "alias", owners: ["pages/filename.md"] }, false],
      [3, absent, true], [4, existing, false], [5, absent, true],
    ] as const) {
      read.mockResolvedValue(inventory(rev, target as ResolvedWire));
      bumpPageInventoryRev();
      await vi.waitFor(() => expect(links[0].hasAttribute("data-missing-page")).toBe(missing));
      expect(links[1].hasAttribute("data-missing-page")).toBe(false);
      await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(calls + rev - 1));
    }
    expect(host.querySelectorAll("a")).toHaveLength(4);
  } finally { dispose(); }
});
