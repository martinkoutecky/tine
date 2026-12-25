import { fromRow } from "../names";
import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { setGraphMeta } from "../graphSession";
import { applyGraphChangesBulk, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { mainPaneRouter, resetTabsToJournals } from "../navigation/router";
import { setConflictPolicyAlwaysAsk } from "../conflictPolicy";
import { PageView } from "../render/Page";
import "../App"; // Use the application's removal/navigation/feed handler.
import { localDayKey } from "../journal";
import { setChangeSummaryBaseline } from "../changeSummary";
import { Settings } from "../settings/Settings";
import { openSettings, closeSettings, setJournalConflicts, openPageContextMenu, closeContextMenu } from "../ui";
import { paneRouter, splitPane, resetPaneLayoutToSingle } from "../navigation/panes";
import { PaneContext } from "../navigation/paneContext";
import { ContextMenu } from "../actions/ContextMenu";
import { setConflictInventory } from "../conflictQueue";
import type { PageRead } from "../types";
import type { ConflictObject, SyncConflictDiff } from "../interface/ipc.gen";

afterEach(() => {
  resetStore(); resetTabsToJournals(); setGraphMeta(null); setConflictPolicyAlwaysAsk(false);
  closeSettings(); setJournalConflicts([]); setConflictInventory({ sync_conflicts: [], vcs_markers: [], queue: [] });
  closeContextMenu(); resetPaneLayoutToSingle();
  vi.restoreAllMocks(); document.body.replaceChildren();
});

it.each(["title", "menu", "split", "moved"] as const)("%s rename preserves the reader's page when its publication precedes the rename answer", async entry => {
  const opened = await backend().loadGraph("");
  if (opened.kind === "focused_existing") throw new Error("missing graph");
  setGraphMeta({ ...opened.meta, root: "/synthetic-title-rename" });
  setChangeSummaryBaseline("0");
  const before: PageRead = { name: "Alpha", title: "Alpha", kind: "page", id: "pages/Alpha.md", rev: "A",
    pre_block: null, blocks: [{ id: "alpha-body", raw: "alpha body", collapsed: false, children: [] }] };
  const after: PageRead = { ...before, name: "Gamma", title: "Gamma", id: "pages/Gamma.md", rev: "B" };
  let moved = false;
  vi.spyOn(backend(), "getPage").mockImplementation(async name => name === "Elsewhere" ? { ...before, name, title: name, id: "pages/Elsewhere.md" } : name === "Gamma" ? after : moved ? null : before);
  const exact = vi.spyOn(backend(), "getPageByPath").mockImplementation(async () => moved ? null : before);
  vi.spyOn(backend(), "renameOffer").mockResolvedValue({ kind: "rename" });
  vi.spyOn(backend(), "renamePage").mockImplementation(async () => {
    moved = true;
    if (entry === "moved") router.openPageTarget(fromRow({ name: "Elsewhere", pageKind: "page" }));
    await applyGraphChangesBulk({ changes: [], answers: { rev: "1", inventoryChanged: true, blockRefCounts: {},
      summary: { rev: "1", pages: ["alpha", "gamma"], blocks: [], linksTo: [], props: {}, inventoryChanged: true, full: false } } });
    return { home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "Alpha", to: "Gamma", path: before.id }], touched: [{ path: before.id!, moved: true }] };
  });
  loadSingle(before);
  const paneId = entry === "split" ? splitPane("main", "row")! : "main";
  const router = paneRouter(paneId);
  router.openPageTarget(fromRow({ name: "Alpha", pageKind: "page" }));
  const root = document.createElement("div"); document.body.append(root);
  const dispose = render(() => <PaneContext.Provider value={{ paneId, router }}><PageView /><ContextMenu /></PaneContext.Provider>, root);
  try {
    await vi.waitFor(() => expect(root.querySelector("h1.page-title")?.textContent).toBe("Alpha"));
    exact.mockClear();
    if (entry === "menu") {
      openPageContextMenu(10, 10, "Alpha", "page", true);
      await vi.waitFor(() => expect(document.querySelector('[data-page-action-id="rename-page"]')).not.toBeNull());
      document.querySelector<HTMLButtonElement>('[data-page-action-id="rename-page"]')!.click();
    } else root.querySelector("h1.page-title")!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    const selector = entry === "menu" ? ".ctx-rename-name" : ".page-title-input";
    await vi.waitFor(() => expect(document.querySelector(selector)).not.toBeNull());
    const input = document.querySelector<HTMLInputElement>(selector)!;
    input.value = "Gamma";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await vi.waitFor(() => expect(root.querySelector("h1.page-title")?.textContent).toBe(entry === "moved" ? "Elsewhere" : "Gamma"));
    expect(root.querySelector(".page-blocks")?.textContent).toContain("alpha body");
    expect(exact).not.toHaveBeenCalled();
  } finally { dispose(); }
});

it.each(["route", "feed"] as const)("Settings Merge replaces the visible stray's text with the keeper in the %s", async surface => {
  const opened = await backend().loadGraph("");
  if (opened.kind === "focused_existing") throw new Error("missing graph");
  setGraphMeta({ ...opened.meta, root: "/synthetic-removed-publication" });
  setChangeSummaryBaseline("0");
  const name = "Oct 26th, 2026";
  const stray: PageRead = { name, title: name, kind: "journal", id: "journals/2026_10_26.md", rev: "stray",
    pre_block: null, blocks: [{ id: "stray-block", raw: "only in stray", collapsed: false, children: [] }] };
  const keeper: PageRead = { ...stray, id: "journals/2026-10-26.md", rev: "merged",
    blocks: [{ id: "keeper-block", raw: "only in keeper", collapsed: false, children: [] }, ...stray.blocks] };
  let merged = false;
  vi.spyOn(backend(), "getPage").mockImplementation(async () => merged ? keeper : stray);
  vi.spyOn(backend(), "getPageByPath").mockImplementation(async path => path === stray.id ? merged ? null : stray : keeper);
  vi.spyOn(backend(), "journalFeedPage").mockImplementation(async () => ({ upcoming: [], pages: [merged ? keeper : stray],
    next_before_day: null, done: true, as_of_day: localDayKey(), view_rev: "1" }));
  vi.spyOn(backend(), "listJournalConflicts").mockImplementation(async () => merged ? [] : [{ title: name, files: [
    { name: "2026-10-26.md", path: keeper.id, canonical: true, preview: "keeper" },
    { name: "2026_10_26.md", path: stray.id, canonical: false, preview: "stray" },
  ] }]);
  const merge = vi.spyOn(backend(), "mergeDuplicateJournalDay").mockImplementation(async () => {
    merged = true;
    await applyGraphChangesBulk({ changes: [], answers: { rev: "1", inventoryChanged: true, blockRefCounts: {},
      summary: { rev: "1", pages: ["oct 26th, 2026"], blocks: [], linksTo: [], props: {}, inventoryChanged: true,
        days: false, journals: false, templates: false, full: false } } });
  });
  if (surface === "route") {
    loadSingle(stray);
    mainPaneRouter.openPageTarget(fromRow({ name: name, pageKind: "journal", path: stray.id }), { inPlace: true });
  }
  const root = document.createElement("div"); document.body.append(root);
  const dispose = render(() => <><PageView /><Settings /></>, root);
  try {
    const body = () => [...root.querySelectorAll(".page-blocks")].map(el => el.textContent).join("\n");
    await vi.waitFor(() => expect(body()).toContain("only in stray"));
    expect(body()).not.toContain("only in keeper");
    setConflictPolicyAlwaysAsk(true);
    openSettings("backups");
    const action = () => [...document.querySelectorAll<HTMLButtonElement>("button")].find(button => button.textContent?.trim() === "Merge");
    await vi.waitFor(() => expect(action()).toBeDefined());
    action()!.click();
    await vi.waitFor(() => expect(merge).toHaveBeenCalledOnce());
    closeSettings();
    await vi.waitFor(() => {
      expect(body()).toContain("only in keeper");
      expect(body()).toContain("only in stray");
    });
  } finally { dispose(); }
});

it.each(["Settings Merge", "duplicate-journal", "sync-copy", "vcs-markers"] as const)("%s: an own publication refreshes the already visible unheld page", async source => {
  const opened = await backend().loadGraph("");
  if (opened.kind === "focused_existing") throw new Error("missing graph");
  setGraphMeta({ ...opened.meta, root: "/synthetic-own-publication" });
  const before: PageRead = { name: "Oct 26th, 2026", title: "Oct 26th, 2026", kind: "journal", id: "journals/2026-10-26.md", rev: "A",
    pre_block: null, blocks: [{ id: "own-before", raw: "only in keeper", collapsed: false, children: [] }] };
  const after = { ...before, rev: "B", blocks: [...before.blocks, { id: "own-after", raw: "only in merged copy", collapsed: false, children: [] }] };
  let disk = before;
  const publish = async () => {
    disk = after;
    await applyGraphChangesBulk({ changes: [], answers: { rev: "1", inventoryChanged: false, blockRefCounts: {},
      summary: { rev: "1", pages: ["oct 26th, 2026"], blocks: [], linksTo: [], props: {}, inventoryChanged: false, full: false } } });
  };
  const diff: SyncConflictDiff = { base_rev: "A", conflict_rev: "copy", rows: [
    { id: "0", kind: "added", mine: { uuid: "", text: "only in keeper", child_count: 0 }, theirs: null, children: [] },
    { id: "1", kind: "removed", mine: null, theirs: { uuid: "", text: "only in merged copy", child_count: 0 }, children: [] },
  ], mine_pre: null, theirs_pre: null, pre_differs: false, blocks_identical: false };
  vi.spyOn(backend(), "duplicateJournalDiff").mockResolvedValue(diff);
  vi.spyOn(backend(), "syncConflictDiff").mockResolvedValue(diff);
  vi.spyOn(backend(), "vcsMarkerConflictDiff").mockResolvedValue({ mine_label: "HEAD", theirs_label: "branch", regions: 1, diff });
  vi.spyOn(backend(), "resolveDuplicateJournalDay").mockImplementation(publish);
  vi.spyOn(backend(), "resolveSyncConflict").mockImplementation(publish);
  vi.spyOn(backend(), "resolveVcsMarkerConflict").mockImplementation(publish);
  vi.spyOn(backend(), "mergeDuplicateJournalDay").mockImplementation(publish);
  vi.spyOn(backend(), "conflictInventory").mockImplementation(() => new Promise(() => {}));
  vi.spyOn(backend(), "listJournalConflicts").mockResolvedValue([{ title: before.name, files: [
    { name: "2026-10-26.md", path: before.id, canonical: true, preview: "keeper" },
    { name: "2026_10_26.md", path: "journals/2026_10_26.md", canonical: false, preview: "copy" },
  ] }]);
  vi.spyOn(backend(), "getPage").mockImplementation(async () => disk);
  vi.spyOn(backend(), "getPageByPath").mockImplementation(async () => disk);
  loadSingle(before);
  mainPaneRouter.openPageTarget(fromRow({ name: before.name, pageKind: "journal" }), { inPlace: true });
  const root = document.createElement("div"); document.body.append(root);
  const dispose = render(() => <><PageView /><Settings /></>, root);
  try {
    await vi.waitFor(() => expect(root.querySelector(".page-blocks")?.textContent).toContain("only in keeper"));
    expect(root.querySelector(".page-blocks")?.textContent).not.toContain("only in merged copy");
    // Own writes bypass the outside-change prompt, just as their host mail does.
    setConflictPolicyAlwaysAsk(true);
    if (source === "Settings Merge") openSettings("backups");
    else {
      const conflict: ConflictObject = { id: "own-artifact", source, page_name: before.name, page_path: before.id, kind: "journal", block_conflicts: 1,
        sides: [{ role: "mine", label: "keeper", path: before.id }, { role: "theirs", label: "copy", path: "journals/2026_10_26.md" }] };
      setConflictInventory({ sync_conflicts: [], vcs_markers: [], queue: [conflict] });
    }
    const action = () => [...document.querySelectorAll<HTMLButtonElement>("button")].find(button => button.textContent?.trim() === (source === "Settings Merge" ? "Merge" : "Apply resolution"));
    await vi.waitFor(() => expect(action()).toBeDefined());
    action()!.click();
    await vi.waitFor(() => expect(disk.rev).toBe("B"));
    closeSettings();
    await vi.waitFor(() => expect(root.querySelector(".page-blocks")?.textContent).toContain("only in merged copy"));
  } finally { dispose(); }
});
