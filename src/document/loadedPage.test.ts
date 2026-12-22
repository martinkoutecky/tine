import { createComputed, createRoot } from "solid-js";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ensurePageLoaded, loadFeed, loadedPage, loadedPageByKey, node, pageEditable, resetStore, setRaw } from "./index";
import { readLoadedPublicationPages, sourceFormatForPage } from "./model";
import { forgetPage, rekeyPageIdentityByPath } from "./workingSet";
import { pageIcon, readPageIconProperty } from "../pageIconBatch";
import { pageIdentityKey } from "../pageIdentity";
import * as names from "../names";
import * as parser from "../text/parse";
import type { PageDto } from "../types";

const page = (name: string, id = `pages/${name}.md`): PageDto & { id: string } => ({
  name, title: name, id, kind: "page", format: "md", pre_block: null,
  blocks: [{ id: `block-${id}`, raw: `text of ${id}`, collapsed: false, children: [] }],
});
const meant = (name: string) => loadedPageByKey(pageIdentityKey(name))?.id;

beforeEach(() => resetStore());
afterEach(() => { vi.restoreAllMocks(); resetStore(); });

it("keeps the two questions apart in the types", () => {
  const key = pageIdentityKey("Inbox");
  // @ts-expect-error an identity key is not the name a page is held under
  loadedPage(key);
  // @ts-expect-error an identity key opens no edit
  pageEditable(key);
  // @ts-expect-error a name is not an identity key
  loadedPageByKey("Inbox");
});

it.each([["Inbox", "inbox"], ["Café", "Cafe\u0301"], ["A/B", "/a/b/"]])(
  "a written name %s means the page loaded as %s, and opens no edit under its own spelling", (name, spelling) => {
    loadFeed([page(name)]);
    expect(loadedPage(spelling)).toBeUndefined();
    expect(pageEditable(spelling)).toBe(false);
    expect(meant(spelling)).toBe(page(name).id);
  },
);

it("draws the live icon for another spelling, and the icon editor reads the page it writes", () => {
  loadFeed([{ ...page("Inbox"), pre_block: "icon:: 📥" }]);
  expect(pageIcon("inbox")).toBe("📥");
  expect(readPageIconProperty("Inbox")).toBe("📥");
  expect(readPageIconProperty("inbox")).toBe("");
});

const TWINS = [["Inbox", "inbox"], ["Café", "Cafe\u0301"], ["A/B", "A/b"]] as const;
const orders = [[0, 1], [1, 0]] as const;
const events = ["none", "reload", "close-other", "rename-self", "rename-other"] as const;
it.each(TWINS.flatMap(twins => orders.flatMap(order => events.flatMap(event => [0, 1].flatMap(at => [true, false].map(ready => [twins, order, event, at, ready] as const))))))(
  "a block stays on its own file: twins %j, load order %j, then %s, block of twin %i, parser ready %s", (twins, order, event, at, ready) => {
    if (!ready) vi.spyOn(parser, "parserReady").mockReturnValue(false);
    for (const i of order) expect(ensurePageLoaded(page(twins[i]))).toBeNull();
    const file = `pages/${twins[at]}.md`, other = twins[1 - at], id = `block-${file}`;
    if (event === "reload") ensurePageLoaded(page(twins[at]));
    if (event === "close-other") forgetPage(other);
    if (event === "rename-self") rekeyPageIdentityByPath(file, "Moved");
    if (event === "rename-other") rekeyPageIdentityByPath(`pages/${other}.md`, "Moved");
    expect(loadedPage(node(id).page)?.id).toBe(file);
    expect(loadedPage(node(id).page)?.roots).toEqual([id]);
    vi.restoreAllMocks();
    setRaw(id, "typed");
    expect(node(id).raw).toBe("typed");
    if (event !== "close-other") expect(node(`block-pages/${other}.md`).raw).toBe(`text of pages/${other}.md`);
  });

it("a name two loaded files share means the file its link opens, whichever loaded last", () => {
  for (const order of orders) for (const owner of ["pages/Inbox.md", "pages/inbox.md"]) {
    resetStore();
    vi.spyOn(names, "ownerFilePath").mockReturnValue(owner);
    for (const at of order) ensurePageLoaded(page(TWINS[0][at]));
    for (const spelling of ["Inbox", "inbox", "INBOX"]) expect(meant(spelling)).toBe(owner);
  }
});

it("a reader follows a name through load, a second file, and closing", () => {
  createRoot(dispose => {
    try {
      const seen: (string | undefined)[] = [];
      createComputed(() => { seen.push(meant("INBOX")); });
      loadFeed([page("Inbox")]);
      ensurePageLoaded(page("Other"));
      ensurePageLoaded(page("inbox"));
      forgetPage("inbox");
      expect(seen).toEqual([undefined, "pages/Inbox.md", "pages/inbox.md", "pages/Inbox.md"]);
    } finally { dispose(); }
  });
});

it("a publication reaches both loaded files of its key", async () => {
  loadFeed([page("Inbox"), page("inbox")]);
  expect((await readLoadedPublicationPages([pageIdentityKey("INBOX")])).map(p => p.id)).toEqual(["pages/Inbox.md", "pages/inbox.md"]);
});

it("before the parser is ready a held page is found and formatted, and its key is indexed once ready", () => {
  const key = pageIdentityKey("inbox");
  const ready = vi.spyOn(parser, "parserReady").mockReturnValue(false);
  loadFeed([{ ...page("Inbox", "pages/Inbox.org"), format: "org" }]);
  expect(loadedPage("Inbox")?.name).toBe("Inbox");
  expect(sourceFormatForPage("Inbox")).toBe("org");
  ready.mockRestore();
  expect(loadedPageByKey(key)?.name).toBe("Inbox");
});
