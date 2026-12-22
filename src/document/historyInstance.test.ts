// GH #305 (master 6a6f955f7): an undo/redo entry describes ONE loaded instance of
// each page it touches. Eviction keeps history, and re-opening the page installs a
// fresh instance carrying whatever the file says now; replaying the old entry would
// restore pre-eviction content and save it under the fresh baseline, which the
// base-revision guard accepts. These tests drive the real undo()/redo() entry points.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { initParser } from "../text/parse";
import { beginPageHeaderEdit, deleteBlock, ensurePageLoaded, finishPageHeaderEdit, flushAll, isDirty, loadFeed, loadedPage, redo, resetStore, setRaw, splitBlock, undo, withUndoUnit } from "./index";
import { installPageContent } from "./workingSet";
import { doc } from "./model";
import { pageToDto } from "./convert";
import { setToasts, toasts } from "../toasts";
import type { BlockDto, PageDto } from "../types";
import { answerOpensFromDocument } from "./host/documentHost.test.support";
import { bindTestHost } from "./host/wiring.test.support";

let serial = 0;
const block = (raw: string): BlockDto => ({ id: `hi-${++serial}`, raw, collapsed: false, children: [] });
const page = (name: string, raws: string[], rev = `r1-${name}`): PageDto & { id: string; rev: string } => ({
  id: `pages/${name}.md`, name, title: name, kind: "page", pre_block: null, rev, blocks: raws.map(block),
});
const raws = (name: string) => loadedPage(name)?.roots.map((id) => doc.byId[id].raw) ?? [];

/** Push `name` out of the working set by loading more than the cap of other pages. */
function evict(name: string) {
  for (let i = 0; i < 90; i++) ensurePageLoaded(page(`Filler ${i}`, ["x"]));
  expect(loadedPage(name)).toBeUndefined();
}

beforeAll(() => initParser());
beforeEach(async () => {
  serial = 0;
  resetStore();
  setToasts([]);
  answerOpensFromDocument(await bindTestHost());
});
afterEach(() => vi.restoreAllMocks());

describe("undo refuses an entry whose page instance is gone (GH #305)", () => {
  it("a structural edit's undo after eviction + external change does not overwrite the file", async () => {
    loadFeed([page("Journal", ["j"])]);
    ensurePageLoaded(page("P", ["keep me", "delete me"]));
    deleteBlock(loadedPage("P")!.roots[1]);
    expect(raws("P")).toEqual(["keep me"]);
    expect(await flushAll()).toBe(true);
    evict("P");
    // The file changed while the page was out of memory; re-opening reads it fresh.
    ensurePageLoaded(page("P", ["changed elsewhere"], "r2-P"));
    undo();
    expect(raws("P")).toEqual(["changed elsewhere"]);
    expect(isDirty("P")).toBe(false);
    expect(toasts().some((t) => /Undo history for this page was discarded/.test(t.message))).toBe(true);
  });

  it("a typing entry's undo after eviction is refused too", async () => {
    loadFeed([page("Journal", ["j"])]);
    ensurePageLoaded(page("P", ["first"]));
    setRaw(loadedPage("P")!.roots[0], "typed");
    expect(await flushAll()).toBe(true);
    evict("P");
    ensurePageLoaded(page("P", ["external"], "r2-P"));
    undo();
    expect(raws("P")).toEqual(["external"]);
    expect(isDirty("P")).toBe(false);
  });

  it("redo is refused the same way", async () => {
    loadFeed([page("Journal", ["j"])]);
    ensurePageLoaded(page("P", ["ab"]));
    splitBlock(loadedPage("P")!.roots[0], 1);
    undo();
    expect(raws("P")).toEqual(["ab"]);
    expect(await flushAll()).toBe(true);
    evict("P");
    ensurePageLoaded(page("P", ["external"], "r2-P"));
    redo();
    expect(raws("P")).toEqual(["external"]);
    expect(isDirty("P")).toBe(false);
  });

  it("an entry on the same live instance still undoes (no false refusal)", () => {
    loadFeed([page("P", ["keep me", "delete me"])]);
    deleteBlock(loadedPage("P")!.roots[1]);
    undo();
    expect(raws("P")).toEqual(["keep me", "delete me"]);
    expect(toasts()).toEqual([]);
  });

  it("an older entry for another page stays usable after one page's history is discarded", async () => {
    loadFeed([page("Journal", ["j"])]);
    setRaw(loadedPage("Journal")!.roots[0], "journal typed");
    ensurePageLoaded(page("P", ["p"]));
    setRaw(loadedPage("P")!.roots[0], "p typed");
    expect(await flushAll()).toBe(true);
    evict("P");
    ensurePageLoaded(page("P", ["external"], "r2-P"));
    undo(); // refused: P's instance is gone
    undo(); // Journal is still the same instance
    expect(raws("Journal")).toEqual(["j"]);
    expect(raws("P")).toEqual(["external"]);
  });

  it.each(["tags:: a", "tags:: a\nalias:: b"])("own reshape preserves deleted header and earlier raw undo (%s)", (header) => {
    const p: PageDto & { id: string; rev: string } = {
      id: "pages/P.md", name: "P", title: "P", kind: "page", format: "md", pre_block: header, rev: "r1-P",
      blocks: [block("alpha"), block("beta")],
    };
    loadFeed([p]);
    setRaw(loadedPage("P")!.roots[0], "alpha\n- child");
    const headerId = beginPageHeaderEdit("P")!;
    expect(headerId).toBeTruthy();
    setRaw(headerId, "");
    finishPageHeaderEdit(headerId);
    expect(doc.byId[headerId]).toBeUndefined();
    const reshaped: PageDto = {
      name: "P", title: "P", kind: "page", format: "md", pre_block: null, rev: "r2-P",
      blocks: [
        { id: "new-0", raw: "alpha", collapsed: false, children: [{ id: "new-0-0", raw: "child", collapsed: false, children: [] }] },
        { id: "new-1", raw: "beta", collapsed: false, children: [] },
      ],
    };
    installPageContent("P", reshaped, undefined, true);
    expect(undo()).toBe(true);
    expect(toasts()).toEqual([]);
    expect(doc.byId[headerId]?.raw).toBe(header);
    expect(undo()).toBe(true);
    expect(toasts()).toEqual([]);
    expect(pageToDto("P")?.pre_block).toBe(header);
    expect(pageToDto("P")?.blocks.map(b => b.raw)).toEqual(["alpha", "beta"]);
    redo();
    expect(pageToDto("P")?.pre_block).toBe(header);
    expect(doc.byId[p.blocks[0].id]?.raw).toBe("alpha\n- child");
    redo();
    expect(pageToDto("P")?.pre_block).toBeFalsy();
    expect(raws("P")).toEqual(["alpha", "beta"]);
    expect(doc.byId["new-0-0"].raw).toBe("child");
  });
});

it("undo after an action that changed nothing takes back the last real change, and redo survives it", () => {
  loadFeed([page("P", ["first"])]);
  setRaw(loadedPage("P")!.roots[0], "typed");
  withUndoUnit("nothing", ["P"], () => undefined);
  expect(undo()).toBe(true);
  expect(raws("P")).toEqual(["first"]);
  withUndoUnit("nothing", ["P"], () => undefined);
  redo();
  expect(raws("P")).toEqual(["typed"]);
});
