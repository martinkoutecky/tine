import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../../interface/backend";
import { bumpGraphEpoch, setGraphMeta } from "../../graphSession";
import { resetPageIndex } from "../../pageIndex";
import type { PaneRouter } from "../../navigation/router";
import { Listbox } from "../../query/QueryListbox";
import { AllPages } from "./AllPages";

const folds = vi.hoisted(() => new Map<string, number>());
vi.mock("../../text/searchFold", async (original) => {
  const real = await original<typeof import("../../text/searchFold")>();
  return { searchFold: (value: string, removeAccents?: boolean) => {
    folds.set(value, (folds.get(value) ?? 0) + 1);
    return real.searchFold(value, removeAccents);
  } };
});

afterEach(() => { resetPageIndex(); setGraphMeta(null); vi.restoreAllMocks(); folds.clear(); document.body.innerHTML = ""; });

const type = (input: HTMLInputElement, value: string) => {
  input.value = value;
  input.dispatchEvent(new InputEvent("input", { bubbles: true }));
};
const setting = (on: boolean) => setGraphMeta({ enable_search_remove_accents: on } as never);

describe("All pages filter", () => {
  it("folds each of 10,000 names once, not once per letter, and again when the accent setting changes", async () => {
    const names = ["Café Notes", ...Array.from({ length: 9999 }, (_, i) => `Page ${i}`)];
    vi.spyOn(backend(), "pageInventory").mockResolvedValue({ rev: "1", answer: { unreadable: [], entries: names.map((name) => ({
      key: name.toLowerCase(), name, is_journal: false, day: null, target: { kind: "existing", id: `pages/${name}.md`, others: [] },
    })) } });
    vi.spyOn(backend(), "pageModified").mockResolvedValue({ rev: "1", answer: [] });
    vi.spyOn(backend(), "pageBacklinkCounts").mockResolvedValue({ rev: "1", answer: [[], []] });
    bumpGraphEpoch();
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => <AllPages router={{} as PaneRouter} />, host);
    try {
      await vi.waitFor(() => expect(host.querySelector(".all-pages-open")).not.toBeNull(), { timeout: 30_000 });
      const found = () => [...host.querySelectorAll(".all-pages-open")].map((el) => el.textContent);
      const input = host.querySelector<HTMLInputElement>(".all-pages-filter")!;
      const folded = () => names.map((name) => folds.get(name) ?? 0);
      expect(new Set(folded())).toEqual(new Set([0]));
      for (const typed of ["c", "ca", "caf", "cafe"]) type(input, typed);
      expect(found()).toEqual(["Café Notes"]);
      expect(new Set(folded())).toEqual(new Set([1]));
      setting(false);
      expect(found()).toEqual([]);
      expect(new Set(folded())).toEqual(new Set([2]));
      type(input, "café");
      expect(found()).toEqual(["Café Notes"]);
      expect(new Set(folded())).toEqual(new Set([2]));
    } finally { dispose(); }
  });
});

describe("a query list's own filter", () => {
  it.each([[true, ["Café", "cafe"]], [false, ["cafe"]]])("finds names as the graph's accent setting (%s) says", (on, expected) => {
    setting(on);
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => <Listbox id="l" label="l" filterable onPick={() => {}}
      options={["Café", "cafe", "Other"].map((label) => ({ key: label, label }))} />, host);
    try {
      type(host.querySelector<HTMLInputElement>(".qs-menu-filter")!, "cafe");
      expect([...host.querySelectorAll(".qs-option-label")].map((el) => el.textContent)).toEqual(expected);
    } finally { dispose(); }
  });
});
