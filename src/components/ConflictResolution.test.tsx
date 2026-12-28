import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { bumpGraphEpoch } from "../graphSession";
import { setToasts, toasts } from "../toasts";
import { outlineMaxDepth } from "../text/outlineDepth.test.support";
import type { ConflictInventory, ConflictObject, DiffRow, SyncConflictDiff } from "../interface/ipc.gen";

// og 8c: the in-page resolver for the two artifact sources (a sync tool's
// conflict copy, a VCS merge's markers). All content is synthetic.

const doc = vi.hoisted(() => ({
  dirty: false,
  conflicted: false,
  applyGraphChange: vi.fn(async () => {}),
  flushPage: vi.fn(async () => true),
}));
vi.mock("../document", async (importOriginal) => ({
  ...await importOriginal<typeof import("../document")>(),
  hasUnsavedText: () => doc.dirty || doc.conflicted,
  isConflicted: () => doc.conflicted,
  applyGraphChange: doc.applyGraphChange,
  flushPage: doc.flushPage,
}));
import { PageConflictResolution } from "../render/ConflictResolution";
import { conflictQueue, setConflictInventory } from "../conflictQueue";
import { resetStore } from "../document";
import { resolutionPublication } from "./ownPublication.test.support";

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
const settle = async () => { for (let i = 0; i < 6; i++) await tick(); };
const view = (text: string) => ({ uuid: "", text, child_count: 0 });

const markerConflict: ConflictObject = {
  id: "markers:pages/Merged.md",
  source: "vcs-markers",
  page_name: "Merged",
  page_path: "pages/Merged.md",
  kind: "page",
  sides: [
    { role: "mine", label: "HEAD" },
    { role: "theirs", label: "feature" },
    { role: "base", label: "merged common ancestors" },
  ],
  block_conflicts: 2,
  markers: ["<<<<<<<", "=======", ">>>>>>>"],
};

const copyConflict: ConflictObject = {
  id: "copy:pages/Plan.sync-conflict-20260705-141233-ABCDEFG.md",
  source: "sync-copy",
  page_name: "Plan",
  page_path: "pages/Plan.md",
  kind: "page",
  sides: [
    { role: "mine", label: "This device", path: "pages/Plan.md" },
    { role: "theirs", label: "sync-conflict-20260705-141233-ABCDEFG", path: "pages/Plan.sync-conflict-20260705-141233-ABCDEFG.md" },
  ],
  block_conflicts: 1,
};

function diff(rows: DiffRow[], rev = "rev-1"): SyncConflictDiff {
  return { base_rev: rev, conflict_rev: "copy-rev", rows, mine_pre: null, theirs_pre: null, pre_differs: false, blocks_identical: false };
}

const threeWayRows: DiffRow[] = [
  { id: "0", kind: "modified", mine: view("TODO ship Friday"), theirs: view("TODO ship Thursday"), children: [], verdict: "theirs-only", suggestion: "theirs" },
  { id: "1", kind: "modified", mine: view("A mine"), theirs: view("A theirs"), children: [], verdict: "both-changed" },
];

function inventoryWith(conflict: ConflictObject): ConflictInventory {
  return {
    sync_conflicts: conflict.source === "sync-copy"
      ? [{ path: conflict.sides[1].path!, base_name: conflict.page_name, base_path: conflict.page_path, kind: "page", tag: conflict.sides[1].label, preview: "" }]
      : [],
    vcs_markers: conflict.source === "vcs-markers" ? [{ path: conflict.page_path, name: conflict.page_name, kind: "page", markers: conflict.markers ?? [] }] : [],
    queue: [conflict],
  };
}

function mount(conflict: ConflictObject) {
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <PageConflictResolution conflict={conflict} />, host);
  return { host, dispose };
}

const button = (host: HTMLElement, text: string) =>
  [...host.querySelectorAll("button")].find((b) => b.textContent?.includes(text))!;

beforeEach(() => {
  doc.dirty = false;
  doc.conflicted = false;
  doc.applyGraphChange.mockClear();
  doc.flushPage.mockClear();
  setToasts([]);
});
afterEach(() => {
  resetStore();
  document.body.innerHTML = "";
  setConflictInventory({ sync_conflicts: [], vcs_markers: [], queue: [] });
  vi.restoreAllMocks();
});

describe("GH #901: resolver choices do what they show", () => {
  it("Apply all suggested leaves a manual choice on a row Tine suggests nothing for", async () => {
    vi.spyOn(backend(), "syncConflictDiff").mockResolvedValue({ ...diff(threeWayRows), three_way: true });
    const sync = vi.spyOn(backend(), "resolveSyncConflict").mockResolvedValue();
    vi.spyOn(backend(), "conflictInventory").mockImplementation(() => new Promise(() => {}));
    const { host, dispose } = mount(copyConflict);
    await settle();
    button(host, "Keep This device").click();
    button(host, "Apply all suggested").click();
    button(host, "Apply resolution").click();
    await settle();
    expect(sync.mock.calls[0][2]).toEqual({ "0": "theirs", "1": "mine" });
    dispose();
  });

  it("Keep both everywhere shows an active choice on one-sided rows", async () => {
    const rows: DiffRow[] = [
      { id: "0", kind: "added", mine: view("only on this device"), theirs: null, children: [] },
      { id: "1", kind: "removed", mine: null, theirs: view("only in the copy"), children: [] },
      { ...threeWayRows[1], id: "2" },
    ];
    vi.spyOn(backend(), "syncConflictDiff").mockResolvedValue(diff(rows));
    const sync = vi.spyOn(backend(), "resolveSyncConflict").mockResolvedValue();
    vi.spyOn(backend(), "conflictInventory").mockImplementation(() => new Promise(() => {}));
    const { host, dispose } = mount(copyConflict);
    await settle();
    button(host, "Keep This device").click();
    button(host, "Keep both everywhere").click();
    await settle();
    const active = [...host.querySelectorAll(".sync-merge-seg.active")].map((b) => b.getAttribute("data-decision"));
    expect(active).toEqual(["mine", "theirs", "both"]);
    button(host, "Apply resolution").click();
    await settle();
    expect(sync.mock.calls[0][2]).toEqual({ "0": "mine", "1": "theirs", "2": "both" });
    dispose();
  });

  it("a three-way review with nothing to suggest does not claim no common version is known", async () => {
    vi.spyOn(backend(), "syncConflictDiff").mockResolvedValue({ ...diff([threeWayRows[1]]), three_way: true });
    vi.spyOn(backend(), "conflictInventory").mockImplementation(() => new Promise(() => {}));
    const { host, dispose } = mount(copyConflict);
    await settle();
    expect(host.textContent).not.toContain("no common version is known");
    expect(host.textContent).toContain("0 of 1 pre-selected");
    dispose();
  });
});

describe("in-page conflict resolution", () => {
  it.each(["mine", "theirs", "both"] as const)("whole-side %s includes the page properties", async (choice) => {
    vi.spyOn(backend(), "syncConflictDiff").mockResolvedValue({ ...diff([threeWayRows[1]]), mine_pre: "status:: local", theirs_pre: "status:: remote", pre_differs: true });
    const sync = vi.spyOn(backend(), "resolveSyncConflict").mockResolvedValue();
    vi.spyOn(backend(), "conflictInventory").mockImplementation(() => new Promise(() => {}));
    const { host, dispose } = mount(copyConflict);
    await settle();
    const label = choice === "both" ? "Keep both everywhere" : choice === "mine" ? "Keep This device" : "Keep Sync copy";
    button(host, label).click();
    expect((host.querySelector("select") as HTMLSelectElement).value).toBe(choice === "both" ? "union" : choice);
    button(host, "Apply resolution").click();
    await settle();
    expect(sync.mock.calls[0][6]).toBe(choice === "both" ? "union" : choice);
    dispose();
  });

  // GH #875: an identical copy used to say "nothing to decide" with no way to
  // act from the page; it now offers Discard copy, which trashes the copy.
  it("discards an identical sync copy from the page", async () => {
    setConflictInventory(inventoryWith({ ...copyConflict, block_conflicts: 0 }));
    vi.spyOn(backend(), "syncConflictDiff").mockResolvedValue({ ...diff([{ id: "0", kind: "unchanged", mine: view("same"), theirs: view("same"), children: [] }]), blocks_identical: true });
    const trash = vi.spyOn(backend(), "trashSyncConflict").mockResolvedValue();
    vi.spyOn(backend(), "conflictInventory").mockImplementation(() => new Promise(() => {}));
    const { host, dispose } = mount({ ...copyConflict, block_conflicts: 0 });
    await settle();
    expect(host.textContent).toContain("nothing to decide");
    button(host, "Discard copy").click();
    await settle();
    expect(trash).toHaveBeenCalledWith(copyConflict.sides[1].path, "delete-page");
    expect(conflictQueue()).toEqual([]);
    expect(toasts().some((t) => t.message.includes("Discarded"))).toBe(true);
    dispose();
  });

  it("settles a vanished sync copy without replacing or reloading the page", async () => {
    setConflictInventory(inventoryWith(copyConflict));
    vi.spyOn(backend(), "syncConflictDiff").mockResolvedValue(diff([threeWayRows[1]]));
    vi.spyOn(backend(), "resolveSyncConflict").mockRejectedValue("conflict-copy-gone");
    vi.spyOn(backend(), "conflictInventory").mockImplementation(() => new Promise(() => {}));
    const { host, dispose } = mount(copyConflict);
    await settle();
    button(host, "Apply resolution").click();
    await settle();
    expect(conflictQueue()).toEqual([]);
    expect(doc.applyGraphChange).not.toHaveBeenCalled();
    expect(toasts().some((t) => t.message.includes("copy is no longer on disk"))).toBe(true);
    dispose();
  });

  it("re-reviews a replaced sync copy and resets whole-side choices", async () => {
    setConflictInventory(inventoryWith(copyConflict));
    const read = vi.spyOn(backend(), "syncConflictDiff").mockResolvedValueOnce(diff([threeWayRows[1]]))
      .mockResolvedValue({ ...diff([threeWayRows[1]]), conflict_rev: "replacement" });
    vi.spyOn(backend(), "resolveSyncConflict").mockRejectedValue("conflict");
    const { host, dispose } = mount(copyConflict);
    await settle();
    button(host, "Keep Sync copy").click();
    button(host, "Apply resolution").click();
    await settle();
    expect(read).toHaveBeenCalledTimes(2);
    expect(host.querySelector('[data-decision="both"].active')).not.toBeNull();
    expect(conflictQueue().map(c => c.id)).toEqual([copyConflict.id]);
    expect(doc.applyGraphChange).not.toHaveBeenCalled();
    dispose();
  });

  it("re-reads an unreadable replacement and displays its explanation", async () => {
    const read = vi.spyOn(backend(), "syncConflictDiff").mockResolvedValueOnce(diff([threeWayRows[1]]))
      .mockRejectedValue("file is not UTF-8");
    vi.spyOn(backend(), "resolveSyncConflict").mockRejectedValue("file is not UTF-8");
    const { host, dispose } = mount(copyConflict);
    await settle();
    button(host, "Apply resolution").click();
    await settle();
    expect(read).toHaveBeenCalledTimes(2);
    expect(host.textContent).toContain("file is not UTF-8");
    expect(button(host, "Apply resolution")).toBeUndefined();
    expect(doc.applyGraphChange).not.toHaveBeenCalled();
    dispose();
  });

  // UI-GRAPH-RESOURCE-OUTLIVES-EPOCH-1112: the comparison read is owned by the
  // graph epoch; a read the epoch outran is asked again rather than leaving
  // "Couldn't read this conflict." in place of a comparison that exists.
  it("shows the comparison, not a read failure, after the epoch moves under the read", async () => {
    const answer = { mine_label: "HEAD", theirs_label: "feature", regions: 2, diff: diff(threeWayRows) };
    let finishFirst!: (value: typeof answer) => void;
    vi.spyOn(backend(), "vcsMarkerConflictDiff")
      .mockImplementationOnce(() => new Promise((finish) => { finishFirst = finish; }))
      .mockResolvedValue(answer);
    const { host, dispose } = mount(markerConflict);
    try {
      await vi.waitFor(() => expect(finishFirst).toBeDefined());
      bumpGraphEpoch();
      finishFirst(answer);
      await vi.waitFor(() => expect(host.querySelector('[data-row-id="0"] .sync-merge-seg.active')?.getAttribute("data-decision")).toBe("theirs"));
      expect(host.querySelector(".page-conflict-count")!.textContent).toBe("2 conflicts");
    } finally { dispose(); }
  });

  it("names the sides the marker file itself named and says why saves are refused", async () => {
    vi.spyOn(backend(), "vcsMarkerConflictDiff").mockResolvedValue({ mine_label: "HEAD", theirs_label: "feature", regions: 2, diff: diff(threeWayRows) });
    const { host, dispose } = mount(markerConflict);
    await settle();
    expect(host.querySelector(".page-conflict-side.mine")!.textContent).toBe("HEAD");
    expect(host.querySelector(".page-conflict-side.theirs")!.textContent).toBe("feature");
    expect(host.querySelector(".page-conflict-side.base")!.textContent).toContain("merged common ancestors");
    expect(host.querySelector(".page-conflict-refusal")!.textContent).toContain("refuses to save");
    dispose();
  });

  it("pre-selects the suggested side, and keeps BOTH where no side is suggested", async () => {
    vi.spyOn(backend(), "vcsMarkerConflictDiff").mockResolvedValue({ mine_label: "HEAD", theirs_label: "feature", regions: 2, diff: diff(threeWayRows) });
    const { host, dispose } = mount(markerConflict);
    await settle();
    const active = (id: string) => host.querySelector(`[data-row-id="${id}"] .sync-merge-seg.active`)!.getAttribute("data-decision");
    expect(active("0")).toBe("theirs");
    expect(active("1")).toBe("both");
    expect(host.querySelector(".page-conflict-count")!.textContent).toBe("2 conflicts");
    dispose();
  });

  it("applies through the guarded marker path with the file's own base_rev, then reloads the page", async () => {
    const live = resolutionPublication(markerConflict);
    setConflictInventory(inventoryWith(markerConflict));
    vi.spyOn(backend(), "vcsMarkerConflictDiff").mockResolvedValue({ mine_label: "HEAD", theirs_label: "feature", regions: 2, diff: diff(threeWayRows, "marker-rev") });
    const resolve = vi.spyOn(backend(), "resolveVcsMarkerConflict").mockImplementation(live.publish);
    const sync = vi.spyOn(backend(), "resolveSyncConflict").mockResolvedValue();
    // The follow-up re-derivation never lands: the object must leave the queue
    // because the guarded write retired it, not because a later walk did.
    vi.spyOn(backend(), "conflictInventory").mockImplementation(() => new Promise(() => {}));
    const { host, dispose } = mount(markerConflict);
    await settle();
    button(host, "Apply resolution").click();
    await settle();
    expect(resolve).toHaveBeenCalledWith("pages/Merged.md", { "0": "theirs", "1": "both" }, "marker-rev", ["replace-page"], "union");
    expect(sync).not.toHaveBeenCalled();
    expect(conflictQueue()).toEqual([]);
    expect(live.shown()).toEqual(["resolved live content"]);
    dispose();
  });

  // L7s6-02: the write lands whatever the panel does meanwhile, so the page and the queue must catch up.
  it("reconciles the page and the queue when the panel closes before the guarded write answers", async () => {
    const live = resolutionPublication(markerConflict);
    setConflictInventory(inventoryWith(markerConflict));
    vi.spyOn(backend(), "vcsMarkerConflictDiff").mockResolvedValue({ mine_label: "HEAD", theirs_label: "feature", regions: 2, diff: diff(threeWayRows, "marker-rev") });
    let land!: () => void;
    vi.spyOn(backend(), "resolveVcsMarkerConflict").mockImplementation(() => new Promise<void>((resolve) => { land = () => { void live.publish().then(resolve); }; }));
    const inventory = vi.spyOn(backend(), "conflictInventory").mockImplementation(() => new Promise(() => {}));
    const { host, dispose } = mount(markerConflict);
    await settle();
    button(host, "Apply resolution").click();
    await settle();
    dispose();
    land();
    await settle();
    expect(conflictQueue()).toEqual([]);
    expect(live.shown()).toEqual(["resolved live content"]);
    expect(inventory).toHaveBeenCalled();
    expect(toasts().filter((toast) => toast.message.includes("Applied"))).toEqual([]); // no success toast from a closed panel
  });

  // og 20a (master ADR 0056): a sync copy reviewed 3-way against the Concord
  // base ledger sends the base's identity back, so the resolve applies a
  // "merged" row only against the base the user saw.
  it("sends the reviewed ledger base back with a sync-copy resolve", async () => {
    setConflictInventory(inventoryWith(copyConflict));
    vi.spyOn(backend(), "syncConflictDiff").mockResolvedValue({ ...diff([threeWayRows[0]], "winner-rev"), three_way: true, merge_base_rev: "base-sha" });
    const sync = vi.spyOn(backend(), "resolveSyncConflict").mockResolvedValue();
    vi.spyOn(backend(), "conflictInventory").mockImplementation(() => new Promise(() => {}));
    const { host, dispose } = mount(copyConflict);
    await settle();
    button(host, "Apply resolution").click();
    await settle();
    expect(sync).toHaveBeenCalledWith(
      "pages/Plan.md", "pages/Plan.sync-conflict-20260705-141233-ABCDEFG.md", { "0": "theirs" },
      "winner-rev", "copy-rev", ["replace-page", "delete-page"], "union", "base-sha",
    );
    dispose();
  });

  it("routes a conflict copy through the sync resolve path, not the marker one", async () => {
    setConflictInventory(inventoryWith(copyConflict));
    const diffCall = vi.spyOn(backend(), "syncConflictDiff").mockResolvedValue(diff([threeWayRows[1]], "winner-rev"));
    const sync = vi.spyOn(backend(), "resolveSyncConflict").mockResolvedValue();
    const marker = vi.spyOn(backend(), "resolveVcsMarkerConflict").mockResolvedValue();
    // The follow-up re-derivation never lands: the object must leave the queue
    // because the guarded write retired it, not because a later walk did.
    vi.spyOn(backend(), "conflictInventory").mockImplementation(() => new Promise(() => {}));
    const { host, dispose } = mount(copyConflict);
    await settle();
    expect(diffCall).toHaveBeenCalledWith("pages/Plan.md", "pages/Plan.sync-conflict-20260705-141233-ABCDEFG.md");
    expect(host.querySelector(".page-conflict-side.theirs")!.textContent).toMatch(/^Sync copy · Jul 5/);
    button(host, "Apply resolution").click();
    await settle();
    expect(sync).toHaveBeenCalledWith(
      "pages/Plan.md", "pages/Plan.sync-conflict-20260705-141233-ABCDEFG.md", { "1": "both" },
      "winner-rev", "copy-rev", ["replace-page", "delete-page"], "union", undefined,
    );
    expect(marker).not.toHaveBeenCalled();
    expect(conflictQueue()).toEqual([]);
    dispose();
  });

  // master 042054c1b: a journal's conflict copy settles and reloads the
  // JOURNAL, addressed by its file and kind, not a same-titled page.
  it("settles a journal conflict copy and reloads it as a journal", async () => {
    const journal: ConflictObject = {
      ...copyConflict,
      id: "copy:journals/2026_07_05.sync-conflict-20260705-141233-ABCDEFG.md",
      page_name: "Jul 5th, 2026",
      page_path: "journals/2026_07_05.md",
      kind: "journal",
      sides: [
        { role: "mine", label: "This device", path: "journals/2026_07_05.md" },
        { role: "theirs", label: "sync-conflict-20260705-141233-ABCDEFG", path: "journals/2026_07_05.sync-conflict-20260705-141233-ABCDEFG.md" },
      ],
    };
    setConflictInventory(inventoryWith(journal));
    const live = resolutionPublication(journal);
    vi.spyOn(backend(), "syncConflictDiff").mockResolvedValue(diff([threeWayRows[1]], "journal-rev"));
    const sync = vi.spyOn(backend(), "resolveSyncConflict").mockImplementation(live.publish);
    vi.spyOn(backend(), "conflictInventory").mockImplementation(() => new Promise(() => {}));
    const { host, dispose } = mount(journal);
    await settle();
    button(host, "Apply resolution").click();
    await settle();
    expect(sync).toHaveBeenCalledWith(
      "journals/2026_07_05.md", "journals/2026_07_05.sync-conflict-20260705-141233-ABCDEFG.md", { "1": "both" },
      "journal-rev", "copy-rev", ["replace-page", "delete-page"], "union", undefined,
    );
    expect(conflictQueue()).toEqual([]);
    expect(live.shown()).toEqual(["resolved live content"]);
    dispose();
  });

  it("saves pending edits first and asks for a fresh review instead of writing over them", async () => {
    doc.dirty = true;
    const read = vi.spyOn(backend(), "vcsMarkerConflictDiff").mockResolvedValue({ mine_label: "HEAD", theirs_label: "feature", regions: 2, diff: diff(threeWayRows) });
    const resolve = vi.spyOn(backend(), "resolveVcsMarkerConflict").mockResolvedValue();
    const { host, dispose } = mount(markerConflict);
    await settle();
    button(host, "Apply resolution").click();
    await settle();
    expect(doc.flushPage).toHaveBeenCalledWith("Merged");
    expect(resolve).not.toHaveBeenCalled();
    expect(read).toHaveBeenCalledTimes(2);
    dispose();
  });

  it("refuses while the page holds its own save conflict", async () => {
    doc.conflicted = true;
    vi.spyOn(backend(), "vcsMarkerConflictDiff").mockResolvedValue({ mine_label: "HEAD", theirs_label: "feature", regions: 2, diff: diff(threeWayRows) });
    const resolve = vi.spyOn(backend(), "resolveVcsMarkerConflict").mockResolvedValue();
    const { host, dispose } = mount(markerConflict);
    await settle();
    button(host, "Apply resolution").click();
    await settle();
    expect(resolve).not.toHaveBeenCalled();
    expect(toasts().map((t) => t.message)).toContain("Resolve this page’s save conflict first with the choice in the red bar, then apply this resolution.");
    dispose();
  });

  it("re-reads the file when the guarded write reports it changed on disk", async () => {
    setConflictInventory(inventoryWith(markerConflict));
    const read = vi.spyOn(backend(), "vcsMarkerConflictDiff").mockResolvedValue({ mine_label: "HEAD", theirs_label: "feature", regions: 2, diff: diff(threeWayRows) });
    vi.spyOn(backend(), "resolveVcsMarkerConflict").mockRejectedValue(new Error("conflict"));
    const { host, dispose } = mount(markerConflict);
    await settle();
    button(host, "Apply resolution").click();
    await settle();
    expect(read).toHaveBeenCalledTimes(2);
    expect(conflictQueue().map((c) => c.id)).toEqual([markerConflict.id]);
    expect(doc.applyGraphChange).not.toHaveBeenCalled();
    expect(toasts().some((t) => t.message.startsWith("The file changed on disk"))).toBe(true);
    dispose();
  });

  it("routes ordinary prose containing 'conflict' through the generic failure path", async () => {
    const read = vi.spyOn(backend(), "vcsMarkerConflictDiff").mockResolvedValue({ mine_label: "HEAD", theirs_label: "feature", regions: 2, diff: diff(threeWayRows) });
    vi.spyOn(backend(), "resolveVcsMarkerConflict").mockRejectedValue(new Error("a conflict of interest"));
    const { host, dispose } = mount(markerConflict);
    await settle();
    button(host, "Apply resolution").click();
    await settle();
    expect(read).toHaveBeenCalledTimes(1);
    expect(toasts().map((t) => t.message)).toContain("Couldn’t resolve it: a conflict of interest");
    dispose();
  });

  it("shows an unreadable conflict as text instead of blanking the page", async () => {
    vi.spyOn(backend(), "vcsMarkerConflictDiff").mockRejectedValue(new Error("io:NotFound"));
    const { host, dispose } = mount(markerConflict);
    await settle();
    expect(host.querySelector(".page-conflict-empty")!.textContent).toBe("Couldn’t read this conflict. (io:NotFound)");
    dispose();
  });
});

// Moved from the retired Settings merge modal (og 15b, I-22 / I-4): both files
// are admitted at the parse cap, so a diff is at most outlineMaxDepth() deep and
// must render in full, in document order.
describe("resolver review depth", () => {
  function deepRows(levels: number): DiffRow[] {
    let row: DiffRow | null = null;
    for (let level = levels; level >= 1; level--) {
      const v = (text: string) => ({ uuid: "", text, child_count: row ? 1 : 0 });
      row = { id: String(level), kind: "modified", mine: v(`mine ${level}`), theirs: v(`copy ${level}`), children: row ? [row] : [] };
    }
    return [row!];
  }
  const shown = () => [...document.querySelectorAll<HTMLElement>(".sync-merge-row")].map((row) => `${row.style.paddingLeft}:${row.querySelector(".mine")?.textContent}`);

  it("renders a conflict diff exactly at the outline cap", async () => {
    vi.spyOn(backend(), "syncConflictDiff").mockResolvedValue(diff(deepRows(outlineMaxDepth())));
    const { dispose } = mount(copyConflict);
    await settle();
    const rows = document.querySelectorAll(".sync-merge-row");
    expect(rows.length).toBe(outlineMaxDepth());
    expect(rows[rows.length - 1].textContent).toContain(`copy ${outlineMaxDepth()}`);
    dispose();
  });

  it("keeps document order and hides an unchanged row with its subtree", async () => {
    const row = (id: string, kind: DiffRow["kind"], children: DiffRow[] = []): DiffRow => ({ id, kind, mine: view(id), theirs: view(id), children });
    vi.spyOn(backend(), "syncConflictDiff").mockResolvedValue(diff([
      row("A", "modified", [row("B", "unchanged", [row("C", "modified")]), row("E", "added")]),
      row("D", "removed"),
    ]));
    const { dispose } = mount(copyConflict);
    await settle();
    expect(shown()).toEqual(["0px:A", "16px:E", "0px:D"]);
    const toggle = document.querySelector<HTMLInputElement>(".sync-merge-showunchanged input")!;
    toggle.checked = true;
    toggle.dispatchEvent(new Event("change", { bubbles: true }));
    await tick();
    expect(shown()).toEqual(["0px:A", "16px:B", "32px:C", "16px:E", "0px:D"]);
    dispose();
  });
});
