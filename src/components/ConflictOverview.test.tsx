import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { JSX } from "solid-js";
import { backend } from "../interface/backend";
import { resetStore } from "../document";
import { setToasts, toasts } from "../toasts";
import type { PaneRouter } from "../navigation/router";
import type { ConflictInventory, ConflictObject, SyncConflict } from "../interface/ipc.gen";
import { ConflictOverview } from "./ConflictOverview";
import * as nameIndex from "../nameIndex";
import { loadLocale, showLocale, t } from "../i18n";
import { ConflictQueueBadge } from "../shell/Sidebar";
import { setConflictInventory } from "../conflictQueue";

// og 8c: the Conflicts overview (the inventory, never a write surface except
// the recoverable Discard copy) and the sidebar badge that opens it.

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
const settle = async () => { for (let i = 0; i < 5; i++) await tick(); };

const copy: SyncConflict = {
  path: "pages/Plan.sync-conflict-20260705-141233-ABCDEFG.md", base_name: "Plan", base_path: "pages/Plan.md",
  kind: "page", tag: "sync-conflict-20260705-141233-ABCDEFG", preview: "copy",
};
const orphan: SyncConflict = {
  path: "pages/Gone.sync-conflict-20260705-141233-ABCDEFG.md", base_name: "Gone", base_path: null,
  kind: "page", tag: "sync-conflict-20260705-141233-ABCDEFG", preview: "orphan",
};
const copyObject: ConflictObject = {
  id: `copy:${copy.path}`, source: "sync-copy", page_name: "Plan", page_path: "pages/Plan.md", kind: "page",
  sides: [{ role: "mine", label: "This device", path: "pages/Plan.md" }, { role: "theirs", label: copy.tag, path: copy.path }],
  block_conflicts: 3,
};
const markerObject: ConflictObject = {
  id: "markers:pages/Merged.md", source: "vcs-markers", page_name: "Merged", page_path: "pages/Merged.md", kind: "page",
  sides: [{ role: "mine", label: "HEAD" }, { role: "theirs", label: "feature" }],
  markers: ["<<<<<<<", ">>>>>>>"],
};
const inventory: ConflictInventory = {
  sync_conflicts: [copy, orphan],
  vcs_markers: [{ path: "pages/Merged.md", name: "Merged", kind: "page", markers: ["<<<<<<<", ">>>>>>>"] }],
  queue: [copyObject, markerObject],
};

function mount(node: () => JSX.Element) {
  const host = document.createElement("div");
  document.body.append(host);
  return { host, dispose: render(node, host) };
}

afterEach(() => {
  setConflictInventory({ sync_conflicts: [], vcs_markers: [], queue: [] });
  setToasts([]);
  document.body.innerHTML = "";
  vi.restoreAllMocks();
});

describe("the conflict overview", () => {
  it("lists every name claimant and opens each exact file with its own kind", async () => {
    const conflict: ConflictObject = {
      id: "name:nov 6th, 2026", source: "duplicate-name", page_name: "Nov 6th, 2026", page_path: "pages/A.org", kind: "page",
      sides: [
        { role: "mine", label: "pages/A.org", path: "pages/A.org", kind: "page" },
        { role: "theirs", label: "journals/2026_11_06.md", path: "journals/2026_11_06.md", kind: "journal" },
      ],
    };
    vi.spyOn(backend(), "conflictInventory").mockResolvedValue({ sync_conflicts: [], vcs_markers: [], queue: [conflict] });
    const router = { openPageTarget: vi.fn() } as unknown as PaneRouter;
    const { host, dispose } = mount(() => <ConflictOverview router={router} />);
    await settle();
    expect(host.textContent).toContain("Opens for this name");
    const journal = [...host.querySelectorAll("button")].find((button) => button.textContent === "journals/2026_11_06.md")!;
    journal.click();
    expect(router.openPageTarget).toHaveBeenCalledWith({ name: "Nov 6th, 2026", path: "journals/2026_11_06.md", pageKind: "journal" });
    dispose();
  });
  it("lists every conflicted page by source with its block count, absent shown as —", async () => {
    vi.spyOn(backend(), "conflictInventory").mockResolvedValue(inventory);
    const router = { openPageTarget: vi.fn() } as unknown as PaneRouter;
    const { host, dispose } = mount(() => <ConflictOverview router={router} />);
    await settle();
    const groups = [...host.querySelectorAll("section")].map((s) => s.getAttribute("aria-label"));
    expect(groups).toEqual(["Sync conflict copies", "Version-control merge markers"]);
    const rows = [...host.querySelectorAll(".conflict-overview-row")].map((r) =>
      [r.querySelector(".conflict-overview-open")!.textContent, r.querySelector(".conflict-overview-count")!.textContent]);
    expect(rows).toEqual([["Plan", "3 blocks"], ["Gone", "—"], ["Merged", "—"]]);
    expect(host.textContent).toContain("its page no longer exists");
    (host.querySelector("button.conflict-overview-open") as HTMLButtonElement).click();
    expect(router.openPageTarget).toHaveBeenCalledWith({ name: "Plan", pageKind: "page", path: "pages/Plan.md" });
    dispose();
  });

  it("discards a sync copy by its own file, after confirmation", async () => {
    const list = vi.spyOn(backend(), "conflictInventory").mockResolvedValue(inventory);
    vi.spyOn(backend(), "confirm").mockResolvedValue(true);
    const trash = vi.spyOn(backend(), "trashSyncConflict").mockResolvedValue();
    const { host, dispose } = mount(() => <ConflictOverview router={{} as PaneRouter} />);
    await settle();
    (host.querySelector(".settings-btn-danger") as HTMLButtonElement).click();
    await settle();
    expect(trash).toHaveBeenCalledWith(copy.path, "delete-page");
    expect(list).toHaveBeenCalledTimes(2);
    dispose();
  });

  it("settles a copy removed while its discard confirmation was open", async () => {
    vi.spyOn(backend(), "conflictInventory").mockResolvedValueOnce(inventory)
      .mockResolvedValue({ sync_conflicts: [], vcs_markers: [], queue: [] });
    vi.spyOn(backend(), "confirm").mockResolvedValue(true);
    vi.spyOn(backend(), "trashSyncConflict").mockRejectedValue("conflict-copy-gone");
    const { host, dispose } = mount(() => <ConflictOverview router={{} as PaneRouter} />);
    await settle();
    (host.querySelector(".settings-btn-danger") as HTMLButtonElement).click();
    await settle();
    expect(host.textContent).toContain("No conflicts.");
    expect(toasts().some((t) => t.message.includes("copy is no longer on disk"))).toBe(true);
    dispose();
  });

  const orphanRow = (host: HTMLElement) =>
    [...host.querySelectorAll(".conflict-overview-row")].find((row) => row.querySelector(".conflict-overview-orphan"))!;
  const button = (row: Element, text: string) =>
    [...row.querySelectorAll("button")].find((b) => b.textContent === text) as HTMLButtonElement;

  it("keeps a copy whose page is gone as a page, and opens it", async () => {
    const list = vi.spyOn(backend(), "conflictInventory").mockResolvedValue(inventory);
    const rename = vi.spyOn(backend(), "renameFileToPage").mockResolvedValue();
    const router = { openPageTarget: vi.fn() } as unknown as PaneRouter;
    const { host, dispose } = mount(() => <ConflictOverview router={router} />);
    await settle();
    expect([...host.querySelectorAll("button")].filter((b) => b.textContent === "Keep as page")).toHaveLength(1);
    button(orphanRow(host), "Keep as page").click();
    await settle();
    expect(rename).toHaveBeenCalledWith(orphan.path, "Gone", "rename-page");
    expect(router.openPageTarget).toHaveBeenCalledWith({ name: "Gone", pageKind: "page" });
    expect(list).toHaveBeenCalledTimes(2);
    dispose();
  });

  it("keeps a copy of a journal day, or of a name in use, under a name that is free", async () => {
    const day: SyncConflict = { ...orphan, path: "journals/2026_12_23.sync-conflict-20261223-141233-ABCDEFG.md", base_name: "Dec 23rd, 2026", kind: "journal" };
    const taken = new Set(["gone", "gone (kept copy)"]);
    vi.spyOn(nameIndex, "resolveName").mockImplementation((name) => taken.has(name.toLowerCase())
      ? { kind: "existing", id: `pages/${name}.org`, others: [], destination: null, day: null }
      : { kind: "absent", id: `pages/${name}.md`, day: null });
    vi.spyOn(backend(), "conflictInventory").mockResolvedValue({ sync_conflicts: [day, orphan], vcs_markers: [], queue: [] });
    const rename = vi.spyOn(backend(), "renameFileToPage").mockResolvedValue();
    const { host, dispose } = mount(() => <ConflictOverview router={{ openPageTarget: vi.fn() } as unknown as PaneRouter} />);
    await settle();
    for (const row of host.querySelectorAll(".conflict-overview-row")) button(row, "Keep as page").click();
    await settle();
    expect(rename.mock.calls.map(([, name]) => name)).toEqual(["Dec 23rd, 2026 (kept copy)", "Gone (kept copy) 2"]);
    dispose();
  });

  it("names a kept copy without the marks a right-to-left interface puts around a name", async () => {
    await loadLocale("fa");
    showLocale("fa");
    const day: SyncConflict = { ...orphan, base_name: "Dec 23rd, 2026", kind: "journal" };
    vi.spyOn(backend(), "conflictInventory").mockResolvedValue({ sync_conflicts: [day], vcs_markers: [], queue: [] });
    const rename = vi.spyOn(backend(), "renameFileToPage").mockResolvedValue();
    const { host, dispose } = mount(() => <ConflictOverview router={{ openPageTarget: vi.fn() } as unknown as PaneRouter} />);
    try {
      await settle();
      button(orphanRow(host), t("conflict-overview-keep-as-page")).click();
      await settle();
      expect(rename.mock.calls.map(([, name]) => name)).toEqual(["Dec 23rd, 2026 (رونوشت نگه‌داشته)"]);
    } finally {
      dispose();
      showLocale("en");
    }
  });

  it("says so when a copy cannot be kept, and leaves it listed", async () => {
    vi.spyOn(backend(), "conflictInventory").mockResolvedValue(inventory);
    vi.spyOn(backend(), "renameFileToPage").mockRejectedValue("a page with that name already exists");
    const { host, dispose } = mount(() => <ConflictOverview router={{} as PaneRouter} />);
    await settle();
    button(orphanRow(host), "Keep as page").click();
    await settle();
    expect(toasts().some((t) => t.kind === "error" && t.message.includes("already exists"))).toBe(true);
    expect(orphanRow(host)).toBeTruthy();
    dispose();
  });

  // Moved from the retired Settings sync-conflict panel (I-20): a confirmation
  // answered after a graph switch must not trash a same-named file in the new graph.
  it("does not discard a sync conflict after its confirmation outlives the graph", async () => {
    vi.spyOn(backend(), "conflictInventory").mockResolvedValue(inventory);
    let finish!: (confirmed: boolean) => void;
    vi.spyOn(backend(), "confirm").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    const trash = vi.spyOn(backend(), "trashSyncConflict").mockResolvedValue();
    const { host, dispose } = mount(() => <ConflictOverview router={{} as PaneRouter} />);
    try {
      await settle();
      (host.querySelector(".settings-btn-danger") as HTMLButtonElement).click();
      resetStore();
      finish(true);
      await tick();
      expect(trash).not.toHaveBeenCalled();
    } finally { dispose(); }
  });

  it("stays a valid page when nothing is left", async () => {
    vi.spyOn(backend(), "conflictInventory").mockResolvedValue({ sync_conflicts: [], vcs_markers: [], queue: [] });
    const { host, dispose } = mount(() => <ConflictOverview router={{} as PaneRouter} />);
    await settle();
    expect(host.querySelector(".conflict-overview-empty")!.textContent).toContain("No conflicts");
    dispose();
  });
});

describe("the sidebar conflict badge", () => {
  it("counts queued pages plus copies whose page is gone, and hides at zero", async () => {
    const { host, dispose } = mount(() => <ConflictQueueBadge />);
    expect(host.querySelector(".conflict-queue-badge")).toBeNull();
    setConflictInventory(inventory);
    await tick();
    expect(host.querySelector(".conflict-queue-badge")!.textContent).toBe("3 conflicts");
    setConflictInventory({ ...inventory, sync_conflicts: [copy], queue: [markerObject] });
    await tick();
    expect(host.querySelector(".conflict-queue-badge")!.textContent).toBe("1 conflict");
    dispose();
  });

  it("closes the mobile navigation drawer when it opens the overview", async () => {
    const done = vi.fn();
    const { host, dispose } = mount(() => <ConflictQueueBadge onActiveNavigationComplete={done} />);
    setConflictInventory(inventory);
    await tick();
    (host.querySelector(".conflict-queue-badge") as HTMLElement).click();
    expect(done).toHaveBeenCalledTimes(1);
    dispose();
  });
});
