import { fromRow, resolveForPlacement } from "../names";
import { describe, expect, it, vi } from "vitest";
import { openKnownGraph, type KnownGraphOpenDeps } from "../shell/Sidebar";
import { favorites, isFavorite, setFavorites, toggleFavorite } from "../ui";
import { pageIdentityKey } from "../pageIdentity";
import { backend } from "../interface/backend";
import { refreshPageIndex, resetPageIndex } from "../pageIndex";
import type { PageInventoryEntryWire, ResolvedWire } from "../interface/ipc.gen";

// Seed the one page index the way the backend would answer (ported from the
// deleted frontend alias-map seeding: the same names, now as inventory rows).
async function seedIndex(...rows: Array<[name: string, target: ResolvedWire, link?: PageInventoryEntryWire["link"]]>) {
  const entries: PageInventoryEntryWire[] = rows.map(([name, target, link]) => ({
    key: pageIdentityKey(name), name, is_journal: false, day: null, target, ...(link && { link }),
  }));
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ rev: "1", answer: { unreadable: [], entries } });
  resetPageIndex();
  await refreshPageIndex();
}
const file = (id: string): ResolvedWire => ({ kind: "existing", id, others: [] });

describe("known graph open gesture", () => {
  it("uses an in-place switch for an ordinary click", async () => {
    const deps: KnownGraphOpenDeps = {
      switchInPlace: vi.fn().mockResolvedValue(undefined),
      openNewWindow: vi.fn().mockResolvedValue(undefined),
    };
    await openKnownGraph("/graphs/a", false, deps);
    expect(deps.switchInPlace).toHaveBeenCalledWith("/graphs/a");
    expect(deps.openNewWindow).not.toHaveBeenCalled();
  });

  it("opens a new OS window for shift-click", async () => {
    const deps: KnownGraphOpenDeps = {
      switchInPlace: vi.fn().mockResolvedValue(undefined),
      openNewWindow: vi.fn().mockResolvedValue({ kind: "loaded" }),
    };
    await openKnownGraph("/graphs/b", true, deps);
    expect(deps.openNewWindow).toHaveBeenCalledWith("/graphs/b");
    expect(deps.switchInPlace).not.toHaveBeenCalled();
  });
});

describe("favorite alias navigation", () => {
  // Favourites open through the door (navigation/index.ts), whose page opens apply resolvePageTarget once;
  // the highlight and the context menu read the same function.
  const resolved = (name: string) => resolveForPlacement(fromRow({ name, pageKind: "page" }));

  it("resolves an alias to its canonical page", async () => {
    await seedIndex(["Canonical", file("pages/Canonical.md")], ["shortcut", { kind: "alias", owners: ["pages/Canonical.md"] }, { name: "Canonical", kind: "page" }]);
    expect(resolved("Shortcut")).toEqual({ name: "Canonical", pageKind: "page" });

    setFavorites([{ name: "Shortcut", kind: "page" }]);
    expect(isFavorite("Canonical", "page")).toBe(true);
    toggleFavorite("Canonical", "page");
    expect(favorites()).toEqual([]);

    resetPageIndex();
    vi.restoreAllMocks();
  });

  it("resolves mixed-case real-page identities", async () => {
    await seedIndex(["page1", file("pages/page1.md")]);
    for (const name of ["Page1", "PAGE1", "pAgE1", "PaGe1"]) expect(resolved(name)).toEqual({ name: "page1", pageKind: "page" });
    resetPageIndex();
    vi.restoreAllMocks();
  });

  it("uses the same contextual Unicode lowercase key as tine_names::page_key", async () => {
    expect(pageIdentityKey(" ΟΣ ")).toBe("ος");
    expect(pageIdentityKey("/Cafe\u{301}/")).toBe("café");
    await seedIndex(["ΟΣ", file("pages/ΟΣ.md")]);
    expect(resolved("ΟΣ")).toEqual({ name: "ΟΣ", pageKind: "page" });
    resetPageIndex();
    vi.restoreAllMocks();
  });
});
