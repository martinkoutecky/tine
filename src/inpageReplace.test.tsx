// @vitest-environment jsdom
// GH #208 / #338: in-page find & replace. The plan is pure (what one block becomes);
// the entry points write through setRaw inside one withUndoUnit and the page
// host's ordinary save. UI-INPAGE-FIND-REPLACE-208.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { initParser } from "./render/parse";
import { backend } from "./backend";
import * as assetCache from "./assetCache";
import { renderedBlocks } from "./lazyObserve";
import type { GraphChange } from "./graphAnswers";
import { applyGraphChange, ensurePageLoaded, flushPage, isConflicted, pageByName, resetStore, undo } from "./document";
import { doc } from "./document/model";
import { closeInPageFind, inPageFindActiveIndex, inPageFindMatches, openInPageFind, setInPageFindQuery, clearInPageFindRenderedTextCacheForTests } from "./inpageFind";
import { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } from "./inpageReplace";
import { mount } from "./tests/blockEditorTestkit";
import { Block } from "./render/BlockView";
import { For } from "solid-js";
import { resetPaneLayoutToSingle } from "./navigation/panes";
import { fromRow } from "./names";
import { closeAllRightSidebarItems, openSidebarTarget } from "./ui";
import { setToasts, toasts } from "./toasts";
import { setGraphMeta } from "./graphSession";
import type { PaneSnapshot } from "./navigation/router";
import type { BlockDto, PageDto } from "./types";
import { answerOpensFromDocument } from "./document/host/documentHost.test.support";
import { bindTestHost, submittedPages, type TestHost } from "./document/host/wiring.test.support";

const ID = "6501f00a-0000-4000-8000-000000000000";

beforeAll(async () => { await initParser(); });

function replaceAllOne(raw: string, query: string, replacement: string, format: "md" | "org" = "md") {
  const name = `One-${++serial}`;
  ensurePageLoaded({ ...pageDto(name, [block(raw)]), id: format === "org" ? `pages/${name}.org` : `pages/${name}.md` });
  findOn(name, query);
  const res = replaceAllInPageFindMatches(replacement);
  return { raw: raws(name)[0], ...res };
}

describe("exact-provenance Replace All: only what the renderer draws as exact plain leaves", () => {
  it("replaces an OG-layout block without skipping or reordering its hidden rows", () => {
    for (const raw of ["foo\ncard-repeats:: 2\nowner:: Ada\nbody", "foo\ncard-repeats:: 2\nowner:: Ada\nbody foo"]) {
      expect(replaceAllOne(raw, "foo", "bar")).toEqual({ raw: raw.replaceAll("foo", "bar"), replaced: raw.endsWith("foo") ? 2 : 1, skipped: 0 });
    }
  });

  it("replaces visible text and a link label but never the link target", () => {
    expect(replaceAllOne("foo [label foo](https://foo.com) foo", "foo", "bar"))
      .toEqual({ raw: "bar [label bar](https://foo.com) bar", replaced: 3, skipped: 0 });
  });

  it("never rewrites a hidden property line", () => {
    const raw = `true story\ncollapsed:: true\nid:: ${ID}`;
    expect(replaceAllOne(raw, "true", "false")).toEqual({ raw: `false story\ncollapsed:: true\nid:: ${ID}`, replaced: 1, skipped: 0 });
    expect(replaceAllOne(raw, "6501f00a", "x").replaced).toBe(0);
  });

  it("replaces task text without moving or replacing its hidden LOGBOOK", () => {
    const raw = "DOING foo\ncollapsed:: true\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:00:00]\n:END:\nDEADLINE: <2026-10-22 Thu>";
    expect(replaceAllOne(raw, "foo", "bar")).toEqual({ raw: raw.replace("foo", "bar"), replaced: 1, skipped: 0 });
    expect(replaceAllOne(raw, "CLOCK", "lost").replaced).toBe(0);
  });

  it("matches as find does (case and accents folded) and keeps the markup around a match", () => {
    expect(replaceAllOne("**Foo** foo café", "foo", "bar").raw).toBe("**bar** bar café");
    expect(replaceAllOne("café", "cafe", "tea").raw).toBe("tea");
  });

  it("proves the occurrence by exact plain leaf instead of trusting link targets", () => {
    expect(replaceAllOne("[x](foo)foo", "foo", "bar")).toEqual({ raw: "[x](foo)bar", replaced: 1, skipped: 0 });
  });

  it("an empty replacement deletes the match", () => {
    expect(replaceAllOne("a-drop-b", "drop", "").raw).toBe("a--b");
  });

  it("handles Check 4 cases: BOM \\uFEFFaab, a**aaa**, 6401 x's, private-use \\uE000, and Org :PROPERTIES: drawer", () => {
    expect(replaceAllOne("\uFEFFaab", "a", "X")).toEqual({ raw: "\uFEFFXXb", replaced: 2, skipped: 0 });
    expect(replaceAllOne("a**aaa**", "aa", "X")).toEqual({ raw: "a**aX**", replaced: 1, skipped: 1 });
    expect(replaceAllOne("needle \uE000", "needle", "X")).toEqual({ raw: "X \uE000", replaced: 1, skipped: 0 });
    expect(replaceAllOne("x".repeat(6401), "x", "y")).toEqual({ raw: "y".repeat(6401), replaced: 6401, skipped: 0 });
    const orgRaw = "body needle\n:PROPERTIES:\n:note: needle\n:END:";
    expect(replaceAllOne(orgRaw, "needle", "X", "org")).toEqual({ raw: "body X\n:PROPERTIES:\n:note: needle\n:END:", replaced: 1, skipped: 1 });
  });

  it("leaves empty-label media targets untouched and starts no timetracking clock when forming DOING", () => {
    expect(replaceAllOne("![](../assets/needle.png)", "needle", "X"))
      .toEqual({ raw: "![](../assets/needle.png)", replaced: 0, skipped: 1, refused: "unprovable" });
    setGraphMeta({ enable_timetracking: true } as never);
    try {
      expect(replaceAllOne("foo alpha", "foo", "DOING")).toEqual({ raw: "DOING alpha", replaced: 1, skipped: 0 });
    } finally {
      setGraphMeta(null);
    }
  });
});

let serial = 0;
const block = (raw: string, children: BlockDto[] = []): BlockDto => ({ id: `rp-${++serial}`, raw, collapsed: false, children });
const pageDto = (name: string, blocks: BlockDto[], extra: Pick<PageDto, "read_only"> = {}): PageDto & { id: string; rev: string } => ({
  id: `pages/${name}.md`, name, title: name, kind: "page", pre_block: null, rev: `rev-${++serial}`, blocks, ...extra,
});
const raws = (name: string) => {
  const out: string[] = [];
  const walk = (ids: readonly string[]) => { for (const id of ids) { out.push(doc.byId[id].raw); walk(doc.byId[id].children); } };
  walk(pageByName(name)?.roots ?? []);
  return out;
};
const pageSnapshot = (name: string): PaneSnapshot => ({ tabs: [{ history: [{ kind: "page", name, pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
const journalsSnapshot = (): PaneSnapshot => ({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });

let host: TestHost;
let disk: Record<string, PageDto>;
beforeEach(async () => {
  serial = 0; resetStore(); setToasts([]); disk = {};
  host = await bindTestHost();
  answerOpensFromDocument(host);
  vi.spyOn(backend(), "getPage").mockImplementation(async (name) => (disk[name] ?? null) as never);
});
afterEach(() => {
  setInPageFindQuery("");
  closeInPageFind({ restoreFocus: false });
  closeAllRightSidebarItems();
  clearInPageFindRenderedTextCacheForTests();
  resetStore();
  resetPaneLayoutToSingle(journalsSnapshot());
  vi.restoreAllMocks();
});

function findOn(name: string, query: string) {
  resetPaneLayoutToSingle(pageSnapshot(name));
  openInPageFind();
  setInPageFindQuery(query);
}

describe("replace through the find panel's state", () => {
  it("replace all edits only the find pane's page, as one undo step", () => {
    ensurePageLoaded(pageDto("Notes", [block("foo one", [block("two foo foo")]), block("nothing")]));
    ensurePageLoaded(pageDto("Side", [block("foo in the sidebar")]));
    openSidebarTarget(fromRow({ name: "Side", pageKind: "page" }));
    findOn("Notes", "foo");
    expect(replaceAllInPageFindMatches("bar")).toEqual({ replaced: 3, skipped: 0 });
    expect(raws("Notes")).toEqual(["bar one", "two bar bar", "nothing"]);
    expect(raws("Side")).toEqual(["foo in the sidebar"]);
    expect(inPageFindMatches()).toEqual([]);
    expect(undo()).toBe(true);
    expect(raws("Notes")).toEqual(["foo one", "two foo foo", "nothing"]);
  });

  it("replace edits the active match and moves on, even when the replacement contains the query", () => {
    ensurePageLoaded(pageDto("Notes", [block("foo foo"), block("foo")]));
    const { dispose } = mount(() => <main data-pane-id="main"><For each={pageByName("Notes")!.roots}>{(id) => <Block id={id} />}</For></main>);
    try {
      findOn("Notes", "foo");
      expect(inPageFindActiveIndex()).toBe(0);
      replaceActiveInPageFindMatch("foo!");
      expect(raws("Notes")).toEqual(["foo! foo", "foo"]);
      expect(inPageFindActiveIndex()).toBe(1);
      replaceActiveInPageFindMatch("foo!");
      expect(raws("Notes")).toEqual(["foo! foo!", "foo"]);
      expect(inPageFindActiveIndex()).toBe(2);
      expect(undo()).toBe(true);
      expect(raws("Notes")).toEqual(["foo! foo", "foo"]);
    } finally { dispose(); }
  });

  it("a read-only page is never written and says so", () => {
    ensurePageLoaded(pageDto("Locked", [block("foo")], { read_only: true }));
    expect(pageByName("Locked")!.readOnly).toBe(true);
    findOn("Locked", "foo");
    expect(replaceAllInPageFindMatches("bar").replaced).toBe(0);
    expect(raws("Locked")).toEqual(["foo"]);
    expect(toasts().some((t) => t.kind === "error")).toBe(true);
  });
});

describe("data safety: the ordinary save, an external change, a conflict", () => {
  it("saves the replaced text through the page host's submit", async () => {
    const submit = vi.spyOn(backend(), "pageSubmit").mockImplementation(async () => null);
    ensurePageLoaded(pageDto("Notes", [block("foo one"), block("two foo")]));
    findOn("Notes", "foo");
    replaceAllInPageFindMatches("bar");
    void flushPage("Notes");
    await vi.waitFor(() => expect(submittedPages(submit, "Notes")).toHaveLength(1));
    expect(submittedPages(submit, "Notes")[0].blocks.map((b) => b.raw)).toEqual(["bar one", "two bar"]);
  });

  it("an external change that lands between find and replace is the text replace edits", async () => {
    ensurePageLoaded(pageDto("Notes", [block("foo one"), block("two foo")]));
    findOn("Notes", "foo");
    expect(inPageFindMatches()).toHaveLength(2);
    disk.Notes = pageDto("Notes", [block("foo one, edited elsewhere"), block("two foo"), block("three foo, added elsewhere")]);
    const change: GraphChange = { name: "Notes", kind: "page", created: false, removed: false };
    await applyGraphChange(change);
    await vi.waitFor(() => expect(raws("Notes")).toHaveLength(3));
    expect(replaceAllInPageFindMatches("bar").replaced).toBe(3);
    expect(raws("Notes")).toEqual(["bar one, edited elsewhere", "two bar", "three bar, added elsewhere"]);
  });

  it("a disk change under an unsaved replace becomes a conflict, never a silent loss", async () => {
    const admitted: Array<{ id: number; key: string }> = [];
    vi.spyOn(backend(), "pageSubmit").mockImplementation(async (_session, id, key) => { admitted.push({ id, key }); return null; });
    ensurePageLoaded(pageDto("Notes", [block("foo one")]));
    findOn("Notes", "foo");
    replaceAllInPageFindMatches("bar");
    void flushPage("Notes");
    await vi.waitFor(() => expect(admitted).toHaveLength(1));
    const { id, key } = admitted[0];
    host.deliver({ key, answer: { id, version: 50, took: true, outcome: { kind: "applied" } }, notice: { conflictReported: true },
      page: { version: 50, conflict: true, risk: false, disk: { kind: "file", rev: "theirs-rev" }, text: { kind: "unchanged" } } });
    expect(isConflicted("Notes")).toBe(true);
    expect(raws("Notes")).toEqual(["bar one"]);
  });
});

describe("F2: off-screen Replace All starts no asset/embed reads and retains nothing", () => {
  it.each([10, 100])("replaces %i off-screen image/embed/query matches with 0 acquireAssetBlob calls and 0 retained cache/blocks", (n) => {
    assetCache.clearAssetBlobCache();
    renderedBlocks.clear();
    const acquireSpy = vi.spyOn(assetCache, "acquireAssetBlob");
    const readAssetSpy = vi.spyOn(backend(), "readAsset");
    const getPageSpy = vi.spyOn(backend(), "getPage");
    const blocks = Array.from({ length: n }, (_, i) =>
      block(`diagram of needle ![](../assets/pic-${i}.png) {{embed [[Other-${i}]]}} {{query (and [[Other-${i}]])}}`));
    ensurePageLoaded(pageDto(`Offscreen_${n}`, blocks));
    findOn(`Offscreen_${n}`, "needle");
    const beforeRendered = renderedBlocks.size;
    expect(replaceAllInPageFindMatches("X")).toEqual({ replaced: n, skipped: 0 });
    expect(acquireSpy).toHaveBeenCalledTimes(0);
    expect(readAssetSpy).toHaveBeenCalledTimes(0);
    expect(getPageSpy).toHaveBeenCalledTimes(0);
    expect(assetCache.__assetCacheStatsForTests()).toEqual({ entries: 0, bytes: 0 });
    expect(renderedBlocks.size).toBe(beforeRendered);
    expect(raws(`Offscreen_${n}`).every((r, i) =>
      r === `diagram of X ![](../assets/pic-${i}.png) {{embed [[Other-${i}]]}} {{query (and [[Other-${i}]])}}`)).toBe(true);
  });
});
