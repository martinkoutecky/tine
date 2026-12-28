import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { createEffect, createRoot } from "solid-js";
import { backend } from "../interface/backend";
import type { GraphAnswersChange } from "../graphAnswers";
import { initParser } from "../text/parse";
import { setConflictPolicyAlwaysAsk } from "../conflictPolicy";
import { applyGraphChange, applyGraphChangesBulk, installExternalChangeUiHandler } from "./external";
import { ensurePageLoaded, loadFeed, pinPageWhileDrafting, resetStore } from "./workingSet";
import { doc, loadedPage } from "./model";
import type { PageRead } from "../types";
import * as pageIdentity from "../pageIdentity";
import { tryFreezeGraphRewrite } from "./graphRewriteState";
import { deliverPendingChanges, onHostPageReady } from "./host/wiring";

beforeAll(() => initParser());
afterEach(() => { resetStore(); setConflictPolicyAlwaysAsk(false); vi.restoreAllMocks(); });
const page = (text: string): PageRead => ({ name: "Loaded", title: "Loaded", kind: "journal", id: "journals/exact.md", rev: text,
  pre_block: null, blocks: [{ id: "loaded-block", raw: text, collapsed: false, children: [] }] });
const publication = (rev: string, pages: string[]): GraphAnswersChange => ({ rev, inventoryChanged: false, blockRefCounts: {},
  summary: { rev, pages, blocks: [], linksTo: [], props: {}, inventoryChanged: false, full: false } });
const publish = (rev: string, pages: string[]) => applyGraphChangesBulk({ changes: [], answers: publication(rev, pages) });
const shown = () => loadedPage("Loaded")?.roots.map(id => doc.byId[id].raw);

it("a publication deferred by a rewrite cannot retire a different file opened under the old name", async () => {
  ensurePageLoaded(page("old owner"));
  const read = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(null);
  const leave = vi.fn();
  installExternalChangeUiHandler(() => ({ pageOpen: () => true, journalsOpen: false, bothVersions: () => {}, leaveRemovedPage: leave, restartJournalFeed: () => {} }));
  const release = tryFreezeGraphRewrite();
  try {
    await publish("1", ["loaded"]);
    ensurePageLoaded({ ...page("new owner"), id: "journals/other.md" });
  } finally { release?.(); }
  deliverPendingChanges();
  await new Promise(resolve => setTimeout(resolve, 0));
  expect(shown()).toEqual(["new owner"]);
  expect(read).not.toHaveBeenCalled();
  expect(leave).not.toHaveBeenCalled();
});

it.each(["before read", "during read"])("a publication waits for a graph rewrite started %s, then still retires a genuinely removed page", async timing => {
  ensurePageLoaded(page("stray"));
  let deliver!: (value: null) => void;
  const read = vi.spyOn(backend(), "getPageByPath").mockImplementationOnce(() => new Promise(resolve => { deliver = resolve; })).mockResolvedValue(null);
  const leave = vi.fn();
  installExternalChangeUiHandler(() => ({ pageOpen: () => true, journalsOpen: false, bothVersions: () => {}, leaveRemovedPage: leave, restartJournalFeed: () => {} }));
  let release: (() => void) | null = null;
  try {
    if (timing === "before read") release = tryFreezeGraphRewrite();
    const pending = publish("1", ["loaded"]);
    if (timing === "during read") {
      await vi.waitFor(() => expect(read).toHaveBeenCalledOnce());
      release = tryFreezeGraphRewrite();
      deliver(null);
    }
    await pending;
    expect(shown()).toEqual(["stray"]);
    expect(leave).not.toHaveBeenCalled();
    expect(read).toHaveBeenCalledTimes(timing === "before read" ? 0 : 1);
    if (timing === "before read") read.mockReset().mockResolvedValue(null);
  } finally { release?.(); }
  // A failed rewrite leaves the old owner loaded: the release's replay must still remove it.
  await vi.waitFor(() => expect(loadedPage("Loaded")).toBeUndefined());
  expect(leave).toHaveBeenCalledExactlyOnceWith("Loaded");
  expect(read).toHaveBeenCalledTimes(timing === "before read" ? 1 : 2);
});

it("any graph freeze, not only a rename, wakes deferred work when it releases", async () => {
  ensurePageLoaded(page("A"));
  const waiter = vi.fn();
  // Graph opening, backup restore and root recovery take the same freeze and may fail, leaving this graph open.
  const release = tryFreezeGraphRewrite();
  try {
    onHostPageReady("Loaded", "probe", waiter);
    deliverPendingChanges();
    expect(waiter).not.toHaveBeenCalled();
  } finally { release?.(); }
  await new Promise(resolve => setTimeout(resolve, 0));
  expect(waiter).toHaveBeenCalledOnce();
});

it("an unloaded own publication costs zero page reads, feed restarts and loaded-page renders", async () => {
  ensurePageLoaded(page("A"));
  const read = vi.spyOn(backend(), "getPage");
  const path = vi.spyOn(backend(), "getPageByPath");
  const restart = vi.fn();
  installExternalChangeUiHandler(() => ({ pageOpen: () => false, journalsOpen: true, restartJournalFeed: restart, bothVersions: () => {}, leaveRemovedPage: () => {} }));
  let renders = 0;
  const dispose = createRoot(dispose => { createEffect(() => { loadedPage("Loaded")?.roots; renders++; }); return dispose; });
  try {
    const initial = renders;
    await publish("1", ["unloaded"]);
    expect(read).not.toHaveBeenCalled();
    expect(path).not.toHaveBeenCalled();
    expect(restart).not.toHaveBeenCalled();
    expect(renders).toBe(initial);
  } finally { dispose(); }
});

it("a loaded feed page takes one exact read, without a feed restart or duplicate delivery", async () => {
  expect(loadFeed([page("A")])).toBe("published");
  const read = vi.spyOn(backend(), "getPage");
  const path = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(page("B"));
  const restart = vi.fn();
  installExternalChangeUiHandler(() => ({ pageOpen: () => true, journalsOpen: true, restartJournalFeed: restart, bothVersions: () => {}, leaveRemovedPage: () => {} }));
  await publish("1", ["loaded", "unloaded"]);
  await publish("1", ["loaded", "unloaded"]);
  expect(shown()).toEqual(["B"]);
  expect(path).toHaveBeenCalledExactlyOnceWith("journals/exact.md");
  expect(read).not.toHaveBeenCalled();
  expect(restart).not.toHaveBeenCalled();
});

it("an own publication deferred by a draft still bypasses the outside-change policy on release", async () => {
  ensurePageLoaded(page("A"));
  setConflictPolicyAlwaysAsk(true);
  const path = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(page("B"));
  const release = pinPageWhileDrafting(() => "Loaded");
  await publish("1", ["loaded"]);
  expect(shown()).toEqual(["A"]);
  expect(path).not.toHaveBeenCalled();
  release();
  await vi.waitFor(() => expect(shown()).toEqual(["B"]));
  expect(path).toHaveBeenCalledOnce();
});

it.each([false, true])("a retired physical target's publication read cannot replace or remove its new owner (missing: %s)", async missing => {
  ensurePageLoaded(page("A"));
  let deliver!: (dto: PageRead | null) => void;
  const read = vi.spyOn(backend(), "getPageByPath")
    .mockImplementationOnce(() => new Promise(resolve => { deliver = resolve; }))
    .mockResolvedValue(page("B"));
  const pending = publish("1", ["loaded"]);
  await vi.waitFor(() => expect(read).toHaveBeenCalledOnce());
  const replacement = { ...page("selected twin"), id: "journals/selected-twin.md" };
  expect(ensurePageLoaded(replacement)).toBeNull();
  deliver(missing ? null : page("B"));
  await pending;
  expect(loadedPage("Loaded")?.id).toBe(replacement.id);
  expect(shown()).toEqual(["selected twin"]);
  expect(read).toHaveBeenCalledOnce();
});

it("a publication carries unchanged loaded pages' native identity keys without recomputing them", async () => {
  ensurePageLoaded(page("A"));
  for (let i = 0; i < 20; i++) ensurePageLoaded({ ...page("untouched"), name: `Untouched ${i}`, id: `pages/untouched-${i}.md` });
  const normalize = vi.spyOn(pageIdentity, "pageIdentityKey");
  vi.spyOn(backend(), "getPageByPath").mockResolvedValue(page("B"));
  await publish("1", ["loaded"]);
  expect(shown()).toEqual(["B"]);
  expect(normalize.mock.calls.filter(([name]) => name.startsWith("Untouched "))).toHaveLength(0);
});

it.each(["own", "external", "external-retitled"] as const)("a missing loaded physical owner uses removal handling after an %s publication", async origin => {
  loadFeed([page("stray")]);
  const exact = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(null);
  const named = vi.spyOn(backend(), "getPage").mockResolvedValue(null);
  const leave = vi.fn(), restart = vi.fn();
  installExternalChangeUiHandler(() => ({ pageOpen: () => true, journalsOpen: true, bothVersions: () => {}, leaveRemovedPage: leave, restartJournalFeed: restart }));
  if (origin === "own") await publish("1", ["loaded"]);
  else await applyGraphChange({ name: origin === "external-retitled" ? "Retitled" : "Loaded", kind: "journal", path: "journals/exact.md", created: false, removed: false });
  expect(loadedPage("Loaded")).toBeUndefined();
  expect(leave).toHaveBeenCalledExactlyOnceWith("Loaded");
  expect(restart).toHaveBeenCalledOnce();
  expect(exact).toHaveBeenCalledTimes(origin !== "external" ? 1 : 0);
  expect(named).toHaveBeenCalledTimes(origin === "external" ? 1 : 0);
});

it("a draft opened during a missing-owner read preserves input until release", async () => {
  ensurePageLoaded(page("stray"));
  let deliver!: (dto: PageRead | null) => void;
  const read = vi.spyOn(backend(), "getPageByPath")
    .mockImplementationOnce(() => new Promise(resolve => { deliver = resolve; }))
    .mockResolvedValue(null);
  const leave = vi.fn();
  installExternalChangeUiHandler(() => ({ pageOpen: () => true, journalsOpen: false, bothVersions: () => {}, leaveRemovedPage: leave, restartJournalFeed: () => {} }));
  const pending = publish("1", ["loaded"]);
  await vi.waitFor(() => expect(read).toHaveBeenCalledOnce());
  const release = pinPageWhileDrafting(() => "Loaded");
  try {
    deliver(null);
    await pending;
    expect(shown()).toEqual(["stray"]);
    expect(leave).not.toHaveBeenCalled();
  } finally { release(); }
  await vi.waitFor(() => expect(loadedPage("Loaded")).toBeUndefined());
  expect(leave).toHaveBeenCalledExactlyOnceWith("Loaded");
  expect(read).toHaveBeenCalledTimes(2);
});

it("a different physical file returned for an exact publication read cannot retire or replace its owner", async () => {
  ensurePageLoaded(page("stray"));
  vi.spyOn(backend(), "getPageByPath").mockResolvedValue({ ...page("keeper"), id: "journals/keeper.md" });
  const leave = vi.fn(), restart = vi.fn();
  installExternalChangeUiHandler(() => ({ pageOpen: () => true, journalsOpen: true, bothVersions: () => {}, leaveRemovedPage: leave, restartJournalFeed: restart }));
  await publish("1", ["loaded"]);
  expect(shown()).toEqual(["stray"]);
  expect(loadedPage("Loaded")?.id).toBe("journals/exact.md");
  expect(leave).not.toHaveBeenCalled();
  expect(restart).not.toHaveBeenCalled();
});
