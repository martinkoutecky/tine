import { createComputed, createRoot } from "solid-js";
import { afterEach, expect, it, vi } from "vitest";
import { ensurePageLoaded, loadFeed, loadedPage, pageByName, pageEditable, resetStore } from "./index";
import { readPageIconProperty } from "../pageIconBatch";
import * as parser from "../render/parse";
import type { PageDto } from "../types";

const page = (name: string): PageDto & { id: string } => ({
  name, title: name, id: `pages/${name}.md`, kind: "page", format: "md", blocks: [], pre_block: null,
});

afterEach(() => {
  vi.restoreAllMocks();
  resetStore();
});

it.each([["Inbox", "inbox"], ["Café", "Cafe\u0301"], ["A/B", "/a/b/"]])(
  "finds %s by native identity without opening an edit slot for %s", (name, spelling) => {
    loadFeed([page(name)]);
    expect(loadedPage(spelling)).toBeUndefined();
    expect(pageEditable(spelling)).toBe(false);
    expect(pageByName(spelling)?.id).toBe(page(name).id);
  },
);

it("reads the loaded icon through an alternate spelling", () => {
  loadFeed([{ ...page("Inbox"), pre_block: "icon:: 📥" }]);
  expect(readPageIconProperty("inbox")).toBe("📥");
});

it("tracks a missing name through a folded hit and exact twin without unrelated reruns", () => {
  createRoot(dispose => {
    try {
      const paths: (string | undefined)[] = [];
      createComputed(() => { paths.push(pageByName("inbox")?.id); });
      loadFeed([page("Inbox")]);
      expect(ensurePageLoaded(page("Other"))).toBeNull();
      expect(ensurePageLoaded(page("inbox"))).toBeNull();
      expect(paths).toEqual([undefined, "pages/Inbox.md", "pages/inbox.md"]);
      expect(pageByName("Inbox")?.id).toBe("pages/Inbox.md");
      expect(pageByName("INBOX")?.id).toBe("pages/inbox.md");
    } finally { dispose(); }
  });
});

it("keeps exact reads available before parser startup and indexes cold records once ready", () => {
  const ready = vi.spyOn(parser, "parserReady").mockReturnValue(false);
  loadFeed([page("Inbox")]);
  expect(pageByName("Inbox")?.name).toBe("Inbox");
  expect(pageByName("inbox")).toBeUndefined();
  ready.mockRestore();
  expect(pageByName("inbox")?.name).toBe("Inbox");
});
