import { describe, expect, it, vi } from "vitest";
import { openKnownGraph, type KnownGraphOpenDeps } from "./Sidebar";
import { favorites, isFavorite, setFavorites, toggleFavorite } from "../ui";
import { pageIdentityKey } from "../pageIdentity";
import { backend } from "../backend";
import { refreshPageIndex, resetPageIndex } from "../pageIndex";
import { current } from "../navigation";
import type { PageInventoryEntry, ResolvedPage } from "../types";

// Seed the one page index the way the backend would answer (ported from the
// deleted frontend alias-map seeding: the same names, now as inventory rows).
async function seedIndex(...rows: Array<[name: string, target: ResolvedPage]>) {
  const entries: PageInventoryEntry[] = rows.map(([name, target]) => ({
    key: pageIdentityKey(name), name, is_journal: false, day: null, target,
  }));
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ rev: "1", entries });
  resetPageIndex();
  await refreshPageIndex();
}
const file = (id: string): ResolvedPage => ({ kind: "existing", id, others: [] });

function expectWrittenRoute(name: string) {
  current().openPageTarget({ name, pageKind: "page" }, { inPlace: true });
  expect(current().route()).toEqual({ kind: "page", name, pageKind: "page" });
}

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
  it("keeps the alias for navigation and recognizes its canonical favorite", async () => {
    await seedIndex(["Canonical", file("pages/Canonical.md")], ["shortcut", { kind: "alias", owners: ["pages/Canonical.md"] }]);
    expectWrittenRoute("Shortcut");

    setFavorites([{ name: "Shortcut", kind: "page" }]);
    expect(isFavorite("Canonical", "page")).toBe(true);
    toggleFavorite("Canonical", "page");
    expect(favorites()).toEqual([]);

    resetPageIndex();
    vi.restoreAllMocks();
  });

  it("passes the user's casing through to the read", async () => {
    await seedIndex(["page1", file("pages/page1.md")]);
    for (const name of ["Page1", "PAGE1", "pAgE1", "PaGe1"]) expectWrittenRoute(name);
    resetPageIndex();
    vi.restoreAllMocks();
  });

  it("uses the same contextual Unicode lowercase key as tine_names::page_key", async () => {
    expect(pageIdentityKey(" ΟΣ ")).toBe("ος");
    expect(pageIdentityKey("/Cafe\u{301}/")).toBe("café");
    await seedIndex(["ΟΣ", file("pages/ΟΣ.md")]);
    expectWrittenRoute("ΟΣ");
    resetPageIndex();
    vi.restoreAllMocks();
  });
});
