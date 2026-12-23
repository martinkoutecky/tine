// Family 22 / master c7fabcd81 (DUP-2): favorites membership answers "is this
// page a favorite?" with ONE key, the names owner's `nameIdentity`. No name
// index is held here, so the folded name answers; what days, aliases and files
// add is tested over a real graph in writtenOpen.test.tsx.
import { beforeEach, describe, expect, it } from "vitest";
import { favoriteOfDeleted, favoritesPublished } from "./favorites";
import { favorites, isFavorite, renamePageInNavigation, setFavorites, toggleFavorite } from "./ui";

beforeEach(() => setFavorites([]));

describe("favorite membership identity (DUP-2)", () => {
  it("a page starred under one spelling reads as favorited under another case", () => {
    setFavorites(["Foo"]);
    expect(isFavorite("foo")).toBe(true);
  });

  it("NFC and NFD spellings are one favorite", () => {
    setFavorites(["Café"]);
    expect(isFavorite("Café")).toBe(true);
  });

  it("toggling under another spelling unstars instead of appending a duplicate", () => {
    setFavorites(["Foo"]);
    toggleFavorite("foo");
    expect(favorites()).toEqual([]);
  });

  // finish-17c (call C2917, the day half): a journal favorite is its day, as a
  // rename's merge counts it, so two spellings of one day are one favorite.
  it("two spellings of one day are one journal favorite", () => {
    setFavorites(["2026_11_02"]);
    expect(isFavorite("Nov 2nd, 2026")).toBe(true);
    toggleFavorite("Nov 2nd, 2026");
    expect(favorites()).toEqual([]);
  });

  it("deleting a page does not drop a journal favorite that shares the name", () => {
    setFavorites(["Aug 25th, 2026"]);
    favoriteOfDeleted("Aug 25th, 2026", "page")();
    expect(favorites()).toEqual([{ name: "Aug 25th, 2026", kind: "journal" }]);
  });

  it("deleting a page removes its favorite under another spelling", () => {
    setFavorites(["foo"]);
    favoriteOfDeleted("Foo", "page")();
    expect(favorites()).toEqual([]);
  });

  // CM step 2 batch 4 (I-12): config.edn's favorites after a rename have one
  // answerer, the backend's config step, which matches another spelling of the
  // page (scenario f2, cm-favorites/scenarios.json). The window adopts it.
  it("rename leaves favorites to the backend and adopts its re-keyed favorite", () => {
    setFavorites(["foo"]);
    renamePageInNavigation("Foo", "Bar");
    expect(favorites()).toEqual([{ name: "foo", kind: "page" }]);
    favoritesPublished(["Bar"], null);
    expect(favorites()).toEqual([{ name: "Bar", kind: "page" }]);
    expect(isFavorite("bar")).toBe(true);
  });
});
