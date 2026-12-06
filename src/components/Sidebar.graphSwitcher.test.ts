import { testPageTarget } from "../tests/pageTarget.test.support";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createRoot } from "solid-js";
import { openKnownGraph, type KnownGraphOpenDeps } from "./Sidebar";
import { resolvePageTarget } from "../navigation/router";
import { favorites, isFavorite, setFavorites, toggleFavorite } from "../ui";
import { pageIdentityKey } from "../pageIdentity";
import { refreshPageIndex, resetPageIndex } from "../pageIndex";
import { backend, type Backend } from "../backend";
import { bumpGraphEpoch, setGraphMeta } from "../graphSession";
import { invalidateBinding } from "../binding";
import { installNameIndex, resolveName } from "../nameIndex";
import { testPublishedBackend } from "../publishedBackend.methods.test.support";

let disposeIndex: (() => void) | undefined;
async function seedIndex(files: Record<string, string>, name: string) {
  const api = testPublishedBackend(files);
  const loaded = await api.loadGraph("");
  if (loaded.kind !== "loaded") throw new Error("Publication did not open");
  vi.spyOn(backend() as Backend & { nameSnapshot: NonNullable<Backend["nameSnapshot"]> }, "nameSnapshot").mockImplementation(() => api.nameSnapshot!());
  vi.spyOn(backend(), "pageInventory").mockImplementation(() => api.pageInventory());
  setGraphMeta(loaded.meta);
  disposeIndex = createRoot(dispose => {
    installNameIndex();
    return dispose;
  });
  await refreshPageIndex();
  await vi.waitFor(() => expect(resolveName(name)).toMatchObject({ kind: "existing", id: Object.keys(files)[0] }));
}

afterEach(() => {
  disposeIndex?.();
  disposeIndex = undefined;
  invalidateBinding();
  bumpGraphEpoch();
  setGraphMeta(null);
  resetPageIndex();
  vi.restoreAllMocks();
});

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
  // Navigation resolves the name once. The favorite marker reads the keyed inventory from the same graph.
  const resolved = (name: string) => resolvePageTarget(testPageTarget({ name, pageKind: "page" }));

  it("resolves an alias to its canonical page", async () => {
    await seedIndex({ "pages/Canonical.md": "alias:: Shortcut\n\n- Body\n" }, "Canonical");
    expect(resolved("Shortcut")).toEqual({ name: "Canonical", pageKind: "page", path: "pages/Canonical.md" });

    setFavorites([{ name: "Shortcut", kind: "page" }]);
    expect(isFavorite("Canonical", "page")).toBe(true);
    toggleFavorite("Canonical", "page");
    expect(favorites()).toEqual([]);

  });

  it("resolves mixed-case real-page identities", async () => {
    await seedIndex({ "pages/page1.md": "- Body\n" }, "page1");
    for (const name of ["Page1", "PAGE1", "pAgE1", "PaGe1"]) expect(resolved(name)).toEqual({ name: "page1", pageKind: "page", path: "pages/page1.md" });
  });

  it("uses the same contextual Unicode lowercase key as tine_names::page_key", async () => {
    expect(pageIdentityKey(" ΟΣ ")).toBe("ος");
    expect(pageIdentityKey("/Cafe\u{301}/")).toBe("café");
    await seedIndex({ "pages/ΟΣ.md": "- Body\n" }, "ΟΣ");
    expect(resolved("ΟΣ")).toEqual({ name: "ΟΣ", pageKind: "page", path: "pages/ΟΣ.md" });
  });
});
