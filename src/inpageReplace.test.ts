// @vitest-environment jsdom
// GH #208 / #338: in-page find & replace. The plan is pure (what one block becomes);
// the entry points write through setRaw inside one withUndoUnit and the page
// host's ordinary save. UI-INPAGE-FIND-REPLACE-208.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { initParser } from "./render/parse";
import { backend } from "./interface/backend";
import type { GraphChange } from "./graphAnswers";
import { applyGraphChange, ensurePageLoaded, flushPage, isConflicted, pageByName, resetStore, undo } from "./document";
import { doc } from "./document/model";
import { activateInPageFindIndex, closeInPageFind, inPageFindActiveIndex, inPageFindMatches, openInPageFind, setInPageFindQuery, clearInPageFindRenderedTextCacheForTests } from "./inpageFind";
import { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } from "./inpageReplace";
import { resetPaneLayoutToSingle } from "./navigation/panes";
import { fromRow } from "./names";
import { closeAllRightSidebarItems, openSidebarTarget } from "./ui";
import { setToasts, toasts } from "./toasts";
import type { PaneSnapshot } from "./navigation/router";
import type { BlockDto, PageDto } from "./types";
import { answerOpensFromDocument } from "./document/host/documentHost.test.support";
import { bindTestHost, submittedPages, type TestHost } from "./document/host/wiring.test.support";

const ID = "6501f00a-0000-4000-8000-000000000000";

function replaceOneBlock(raw: string, query: string, replacement: string, ordinal?: number, format: "md" | "org" = "md") {
  resetStore();
  clearInPageFindRenderedTextCacheForTests();
  ensurePageLoaded({ ...pageDto("One", [block(raw)]), format });
  findOn("One", query);
  if (ordinal !== undefined) {
    activateInPageFindIndex(ordinal);
    const out = replaceActiveInPageFindMatch(replacement);
    return { raw: raws("One")[0], replaced: out.replaced, skipped: out.skipped };
  }
  const out = replaceAllInPageFindMatches(replacement);
  return { raw: raws("One")[0], replaced: out.replaced, skipped: out.skipped };
}

beforeAll(async () => { await initParser(); });

describe("one-producer replace: only what find counts, only proven content ranges", () => {
  it("replaces an OG-layout block without skipping or reordering its hidden rows", () => {
    for (const raw of ["foo\ncard-repeats:: 2\nowner:: Ada\nbody", "foo\ncard-repeats:: 2\nowner:: Ada\nbody foo"]) {
      expect(replaceOneBlock(raw, "foo", "bar")).toEqual({ raw: raw.replaceAll("foo", "bar"), replaced: raw.endsWith("foo") ? 2 : 1, skipped: 0 });
    }
  });

  it("replaces visible text and a link label but never the link target", () => {
    // A raw-text replace would rewrite https://foo.com as well.
    expect(replaceOneBlock("foo [label foo](https://foo.com) foo", "foo", "bar"))
      .toEqual({ raw: "bar [label bar](https://foo.com) bar", replaced: 3, skipped: 0 });
  });

  it("never rewrites a hidden property line", () => {
    const raw = `true story\ncollapsed:: true\nid:: ${ID}`;
    expect(replaceOneBlock(raw, "true", "false")).toEqual({ raw: `false story\ncollapsed:: true\nid:: ${ID}`, replaced: 1, skipped: 0 });
    expect(replaceOneBlock(raw, "6501f00a", "x").replaced).toBe(0);
  });

  it("replaces task text without moving or replacing its hidden LOGBOOK", () => {
    const raw = "DOING foo\ncollapsed:: true\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:00:00]\n:END:\nDEADLINE: <2026-10-22 Thu>";
    expect(replaceOneBlock(raw, "foo", "bar")).toEqual({raw: raw.replace("foo", "bar"), replaced: 1, skipped: 0});
    expect(replaceOneBlock(raw, "CLOCK", "lost").replaced).toBe(0);
  });

  it("replaces only the requested occurrence", () => {
    expect(replaceOneBlock("foo foo foo", "foo", "bar", 1).raw).toBe("foo bar foo");
  });

  it("matches as find does (case and accents folded) and keeps the markup around a match", () => {
    expect(replaceOneBlock("**Foo** foo café", "foo", "bar").raw).toBe("**bar** bar café");
    expect(replaceOneBlock("café", "cafe", "tea").raw).toBe("tea");
  });

  it("proves the occurrence instead of trusting the first equal letters", () => {
    // Rendered "xfoo": an order-only alignment lands on the link target "foo".
    expect(replaceOneBlock("[x](foo)foo", "foo", "bar")).toEqual({ raw: "[x](foo)bar", replaced: 1, skipped: 0 });
  });

  it("an empty replacement deletes the match", () => {
    expect(replaceOneBlock("a-drop-b", "drop", "").raw).toBe("a--b");
  });

  it("replaces content inside image alt, block-ref labels, fenced code, and visible property values while skipping inline math", () => {
    expect(replaceOneBlock("see ![image.png](../assets/image_1700000000000_0.png) image", "image", "X"))
      .toEqual({ raw: "see ![X.png](../assets/image_1700000000000_0.png) X", replaced: 2, skipped: 0 });
    expect(replaceOneBlock(`[needle](((${ID}))) and needle`, "needle", "X"))
      .toEqual({ raw: `[X](((${ID}))) and X`, replaced: 2, skipped: 0 });
    expect(replaceOneBlock("needle $needle$ needle", "needle", "X"))
      .toEqual({ raw: "X $needle$ X", replaced: 2, skipped: 1 });
    expect(replaceOneBlock("needle $\\needle{x}$", "needle", "X"))
      .toEqual({ raw: "X $\\needle{x}$", replaced: 1, skipped: 1 });
    expect(replaceOneBlock("foo\n```js\nfoo\n```\nfoo", "foo", "X"))
      .toEqual({ raw: "X\n```js\nX\n```\nX", replaced: 3, skipped: 0 });
    expect(replaceOneBlock("needle\nkey:: needle", "needle", "X"))
      .toEqual({ raw: "X\nkey:: X", replaced: 2, skipped: 0 });
    expect(replaceOneBlock("body needle\n:PROPERTIES:\n:note: needle\n:END:", "needle", "X", undefined, "org"))
      .toEqual({ raw: "body X\n:PROPERTIES:\n:note: X\n:END:", replaced: 2, skipped: 0 });
  });

  it("replaces quoted property values on Replace All as on develop (F3)", () => {
    expect(replaceOneBlock('key:: "needle, x"', "needle", "X"))
      .toEqual({ raw: 'key:: "X, x"', replaced: 1, skipped: 0 });
  });

  it("replaces a highlighted match inside a fenced code block on single Replace (F4)", () => {
    expect(replaceOneBlock("foo\n```js\nfoo\n```\nfoo", "foo", "X", 1))
      .toEqual({ raw: "foo\n```js\nX\n```\nfoo", replaced: 1, skipped: 0 });
    expect(replaceOneBlock("x\n```js\nvar js\nvar js\n```\nplain js", "js", "X", 0))
      .toEqual({ raw: "x\n```js\nvar X\nvar js\n```\nplain js", replaced: 1, skipped: 0 });
  });

  it("skips names, targets, URLs, and syntax chrome while replacing every writable occurrence (R1)", () => {
    expect(replaceOneBlock("go <https://a.com> https", "https", "X"))
      .toEqual({ raw: "go <https://a.com> X", replaced: 1, skipped: 1 });
    expect(replaceOneBlock("go https://needle.com needle", "needle", "X"))
      .toEqual({ raw: "go https://needle.com X", replaced: 1, skipped: 1 });
    expect(replaceOneBlock("go [[https://needle.com]] needle", "needle", "X", undefined, "org"))
      .toEqual({ raw: "go [[https://needle.com]] X", replaced: 1, skipped: 1 });
    expect(replaceOneBlock("![](../assets/needle.png)", "needle", "X"))
      .toEqual({ raw: "![](../assets/needle.png)", replaced: 0, skipped: 1 });
    expect(replaceOneBlock("![needle](a.png) needle <b>n&#101;edle</b>", "needle", "X"))
      .toEqual({ raw: "![X](a.png) X <b>n&#101;edle</b>", replaced: 2, skipped: 0 });
    expect(replaceOneBlock(`((${ID})) needle needle`, "needle", "X"))
      .toEqual({ raw: `((${ID})) X X`, replaced: 2, skipped: 0 });
    expect(replaceOneBlock("key:: key", "key", "X"))
      .toEqual({ raw: "key:: X", replaced: 1, skipped: 1 });
    expect(replaceOneBlock("foo [[foo]] #foo foo", "foo", "X"))
      .toEqual({ raw: "X [[foo]] #foo X", replaced: 2, skipped: 2 });
    expect(replaceOneBlock("TODO foo", "TODO", "X"))
      .toEqual({ raw: "TODO foo", replaced: 0, skipped: 1 });
    expect(replaceOneBlock("> [!NOTE] title\n> body", "NOTE", "X"))
      .toEqual({ raw: "> [!NOTE] title\n> body", replaced: 0, skipped: 1 });
    expect(replaceOneBlock("<span>needle</span> needle", "span", "X"))
      .toEqual({ raw: "<span>needle</span> needle", replaced: 0, skipped: 2 });
    expect(replaceOneBlock("<span>needle</span> needle", "needle", "X"))
      .toEqual({ raw: "<span>needle</span> X", replaced: 1, skipped: 1 });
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
