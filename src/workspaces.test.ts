import { testPageTarget } from "./tests/pageTarget.test.support";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "./backend";
import { layoutPaneIds, layoutRoot, paneRouter, resetPaneLayoutToSingle, restorePaneLayout } from "./navigation/panes";
import type { PaneSnapshot } from "./navigation/router";
import { buildPersistedSession, restoreSession } from "./session";
import { flushAll, resetStore } from "./document";
import { bindTestHost } from "./document/host/wiring.test.support";
import { expectNoPageWrites, spyPageWrites } from "./pageWrites.test.support";
import { applySidebarSession, rightSidebar } from "./ui";
import { setToasts, toasts } from "./toasts";
import {
  activeWorkspaceId,
  createWorkspace,
  deleteWorkspace,
  initializeWorkspaces,
  renameWorkspace,
  resetWorkspacesForTest,
  switchWorkspace,
  workspaces,
} from "./workspaces";

const journals = (): PaneSnapshot => ({
  tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }],
  activeIndex: 0,
});

const pages = (names: string[], activeIndex = 0): PaneSnapshot => ({
  tabs: names.map((name) => ({
    history: [{ kind: "page", name, pageKind: "page" }],
    pos: 0,
    pinned: false,
  })),
  activeIndex,
});

function registryFromCurrent() {
  return JSON.stringify({
    version: 1,
    activeId: "default",
    workspaces: [{ id: "default", name: "", blob: buildPersistedSession() }],
  });
}

beforeEach(() => {
  resetPaneLayoutToSingle(journals());
  applySidebarSession({ right: false, items: [] });
  resetWorkspacesForTest();
  vi.restoreAllMocks();
});

describe("named workspace switching", () => {
  it("restores the registry's active workspace after a crash between registry and session saves", async () => {
    resetPaneLayoutToSingle(pages(["Old session"]));
    const oldSession = { ...buildPersistedSession(), workspaceId: "old" };
    resetPaneLayoutToSingle(pages(["Target workspace"]));
    const targetSession = { ...buildPersistedSession(), workspaceId: "target" };
    resetPaneLayoutToSingle(journals());
    vi.spyOn(backend(), "loadSession").mockResolvedValue(JSON.stringify(oldSession));
    vi.spyOn(backend(), "loadWorkspaces").mockResolvedValue(JSON.stringify({
      version: 1,
      activeId: "target",
      workspaces: [
        { id: "old", name: "Old", blob: oldSession },
        { id: "target", name: "Target", blob: targetSession },
      ],
    }));
    await restoreSession();
    expect(activeWorkspaceId()).toBe("target");
    expect(paneRouter("main").route()).toEqual({ kind: "page", name: "Target workspace", pageKind: "page" });
  });
  it("uses the active workspace snapshot when the live session file is missing", async () => {
    resetPaneLayoutToSingle(pages(["Parked page"]));
    const parked = buildPersistedSession();
    resetPaneLayoutToSingle(journals());
    vi.spyOn(backend(), "loadSession").mockResolvedValue(null);
    vi.spyOn(backend(), "loadWorkspaces").mockResolvedValue(JSON.stringify({
      version: 1, activeId: "default",
      workspaces: [{ id: "default", name: "", blob: parked }],
    }));
    await restoreSession();
    expect(paneRouter("main").route()).toEqual({ kind: "page", name: "Parked page", pageKind: "page" });
  });
  it("keeps an interphase live edit made after the session read before registry initialization", async () => {
    resetPaneLayoutToSingle(pages(["Old session"]));
    const old = { ...buildPersistedSession(), workspaceId: "old" };
    resetPaneLayoutToSingle(pages(["Parked target"]));
    const parked = { ...buildPersistedSession(), workspaceId: "target" };
    resetPaneLayoutToSingle(journals());
    vi.spyOn(backend(), "loadSession").mockResolvedValue(JSON.stringify(old));
    let finishRegistry!: (raw: string) => void;
    const loadRegistry = vi.spyOn(backend(), "loadWorkspaces").mockImplementation(() => new Promise((resolve) => { finishRegistry = resolve; }));
    const registry = JSON.stringify({
      version: 1, activeId: "target", workspaces: [
        { id: "old", name: "Old", blob: old },
        { id: "target", name: "Target", blob: parked },
      ],
    });
    const pending = restoreSession();
    await vi.waitFor(() => expect(loadRegistry).toHaveBeenCalledOnce());
    expect(paneRouter("main").route()).toEqual({ kind: "page", name: "Old session", pageKind: "page" });
    paneRouter("main").openPageTarget(testPageTarget({ name: "Live edit", pageKind: "page" }));
    finishRegistry(registry);
    await pending;
    expect(loadRegistry).toHaveBeenCalled();
    expect(paneRouter("main").route()).toEqual({ kind: "page", name: "Live edit", pageKind: "page" });
    expect(toasts().some((toast) => toast.message.includes("workspace recovery"))).toBe(true);
    setToasts([]);
  });
  it("does not replace an edit between session application and registry initialization", async () => {
    resetPaneLayoutToSingle(pages(["Old session"]));
    const old = { ...buildPersistedSession(), workspaceId: "old" };
    resetPaneLayoutToSingle(pages(["Parked target"]));
    const parked = { ...buildPersistedSession(), workspaceId: "target" };
    resetPaneLayoutToSingle(journals());
    let finishSession!: (raw: string) => void;
    vi.spyOn(backend(), "loadSession").mockImplementation(() => new Promise((resolve) => { finishSession = resolve; }));
    const loadRegistry = vi.spyOn(backend(), "loadWorkspaces").mockResolvedValue(JSON.stringify({
      version: 1, activeId: "target", workspaces: [
        { id: "old", name: "Old", blob: old },
        { id: "target", name: "Target", blob: parked },
      ],
    }));
    const pending = restoreSession();
    finishSession(JSON.stringify(old));
    await Promise.resolve();
    await Promise.resolve();
    expect(paneRouter("main").route()).toEqual({ kind: "page", name: "Old session", pageKind: "page" });
    expect(loadRegistry).not.toHaveBeenCalled();
    paneRouter("main").openPageTarget(testPageTarget({ name: "Interphase edit", pageKind: "page" }));
    await pending;
    expect(paneRouter("main").route()).toEqual({ kind: "page", name: "Interphase edit", pageKind: "page" });
    expect(toasts().some((toast) => toast.message.includes("workspace recovery"))).toBe(true);
    setToasts([]);
  });
  it("does not publish a workspace when the live session save fails", async () => {
    vi.spyOn(backend(), "loadWorkspaces").mockResolvedValue(registryFromCurrent());
    const saveRegistry = vi.spyOn(backend(), "saveWorkspaces").mockResolvedValue("durable");
    vi.spyOn(backend(), "saveSession").mockRejectedValue(new Error("session disk full"));
    await initializeWorkspaces();
    await expect(createWorkspace("Second")).rejects.toThrow("session disk full");
    expect(saveRegistry).not.toHaveBeenCalled();
    expect(activeWorkspaceId()).toBe("default");
  });
  it("reloads a published registry after a post-rename sync failure before the next write", async () => {
    let disk = registryFromCurrent();
    let failOnce = true;
    vi.spyOn(backend(), "loadWorkspaces").mockImplementation(async () => disk);
    vi.spyOn(backend(), "saveWorkspaces").mockImplementation(async (raw) => {
      disk = raw;
      if (failOnce && JSON.parse(raw).workspaces[0].name === "First") {
        failOnce = false;
        throw new Error("injected directory sync I/O failure");
      }
      return "durable";
    });
    await initializeWorkspaces();
    await expect(renameWorkspace("default", "First")).rejects.toThrow("injected directory sync");
    await createWorkspace("Second");
    expect(JSON.parse(disk).workspaces.map((workspace: { name: string }) => workspace.name)).toEqual(["First", "Second"]);
  });
  it("installs a visible registry even when its directory sync failed", async () => {
    vi.spyOn(backend(), "loadWorkspaces").mockResolvedValue(registryFromCurrent());
    const save = vi.spyOn(backend(), "saveWorkspaces")
      .mockResolvedValueOnce("published-unsynced")
      .mockResolvedValue("durable");
    await initializeWorkspaces();
    await renameWorkspace("default", "First");
    expect(workspaces()[0].name).toBe("First");
    await createWorkspace("Second");
    expect(JSON.parse(save.mock.calls[1][0]).workspaces.map((workspace: { name: string }) => workspace.name)).toEqual(["First", "Second"]);
  });
  it("does not install an old graph registry after its read finishes on another graph", async () => {
    let finish!: (raw: string) => void;
    vi.spyOn(backend(), "loadWorkspaces").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    const pending = initializeWorkspaces();
    await Promise.resolve();
    resetStore();
    finish(registryFromCurrent());
    await expect(pending).rejects.toThrow(/graph/i);
    expect(workspaces()).toEqual([]);
  });

  it("clears the old registry when the new graph registry cannot be read", async () => {
    vi.spyOn(backend(), "loadWorkspaces").mockResolvedValueOnce(registryFromCurrent()).mockRejectedValueOnce(new Error("unreadable"));
    await initializeWorkspaces();
    resetStore();
    await expect(initializeWorkspaces()).rejects.toThrow("unreadable");
    expect(workspaces()).toEqual([]);
    expect(activeWorkspaceId()).toBe("");
    expect(buildPersistedSession().workspaceId).toBeUndefined();
  });

  it("does not persist a workspace switch queued before a graph reset", async () => {
    vi.spyOn(backend(), "loadWorkspaces").mockResolvedValue(registryFromCurrent());
    const save = vi.spyOn(backend(), "saveWorkspaces").mockResolvedValue("durable");
    await initializeWorkspaces();
    const pending = switchWorkspace("default");
    resetStore();
    await expect(pending).rejects.toThrow(/graph/i);
    expect(save).not.toHaveBeenCalled();
  });

  it("restores the first workspace's routed tabs and split layout after creating and using a second", async () => {
    restorePaneLayout(
      {
        kind: "split",
        dir: "row",
        ratio: 0.4,
        children: [
          { kind: "pane", paneId: "main" },
          { kind: "pane", paneId: "research" },
        ],
      },
      new Map([
        ["main", pages(["Project alpha", "Decisions"], 1)],
        ["research", pages(["Source notes"])],
      ]),
      "research"
    );
    vi.spyOn(backend(), "loadWorkspaces").mockResolvedValue(registryFromCurrent());
    vi.spyOn(backend(), "saveWorkspaces").mockResolvedValue("durable");
    vi.spyOn(backend(), "saveSession").mockResolvedValue();

    await initializeWorkspaces();
    await renameWorkspace("default", "Alpha");
    const secondId = await createWorkspace("Beta");
    expect(layoutPaneIds()).toEqual(["main"]);
    expect(paneRouter("main").snapshot().tabs[0].history[0]).toEqual({ kind: "journals" });

    resetPaneLayoutToSingle(pages(["Project beta"]));
    await switchWorkspace("default");

    expect(activeWorkspaceId()).toBe("default");
    expect(layoutRoot()).toEqual({
      kind: "split",
      dir: "row",
      ratio: 0.4,
      children: [
        { kind: "pane", paneId: "main" },
        { kind: "pane", paneId: "research" },
      ],
    });
    expect(paneRouter("main").snapshot().tabs.map((tab) => tab.history[tab.pos])).toEqual([
      { kind: "page", name: "Project alpha", pageKind: "page" },
      { kind: "page", name: "Decisions", pageKind: "page" },
    ]);
    expect(paneRouter("research").snapshot().tabs[0].history[0]).toEqual({
      kind: "page",
      name: "Source notes",
      pageKind: "page",
    });
    expect(workspaces().map(({ id, name }) => ({ id, name }))).toEqual([
      { id: "default", name: "Alpha" },
      { id: secondId, name: "Beta" },
    ]);
  });

  it("keeps the sidebar tab tree (nesting and collapse) across a workspace switch (GH #704)", async () => {
    const tree = pages(["Group", "Child", "Grandchild", "Loose"]);
    tree.tabs[1] = { ...tree.tabs[1], parent: 0 };
    tree.tabs[2] = { ...tree.tabs[2], parent: 1 };
    tree.tabs[0] = { ...tree.tabs[0], collapsed: true };
    resetPaneLayoutToSingle(tree);
    vi.spyOn(backend(), "loadWorkspaces").mockResolvedValue(registryFromCurrent());
    vi.spyOn(backend(), "saveWorkspaces").mockResolvedValue("durable");
    vi.spyOn(backend(), "saveSession").mockResolvedValue();

    await initializeWorkspaces();
    await createWorkspace("Other");
    expect(paneRouter("main").tabs().every((t) => t.parent === null)).toBe(true);
    await switchWorkspace("default");

    const tabs = paneRouter("main").snapshot().tabs;
    expect(tabs.map((t) => [t.parent, t.collapsed])).toEqual([
      [undefined, true],
      [0, undefined],
      [1, undefined],
      [undefined, undefined],
    ]);
  });
  it("never calls a graph writer across switch, new, rename, and delete", async () => {
    resetPaneLayoutToSingle(pages(["Byte-identical page"]));
    vi.spyOn(backend(), "loadWorkspaces").mockResolvedValue(registryFromCurrent());
    vi.spyOn(backend(), "saveWorkspaces").mockResolvedValue("durable");
    vi.spyOn(backend(), "saveSession").mockResolvedValue();
    await bindTestHost();
    const writes = spyPageWrites();

    await initializeWorkspaces();
    await renameWorkspace("default", "One");
    const secondId = await createWorkspace("Two");
    await switchWorkspace("default");
    await switchWorkspace(secondId);
    await deleteWorkspace(secondId);

    // A barrier sends any input the transitions produced; there must be none.
    expect(await flushAll()).toBe(true);
    expectNoPageWrites(writes);
    expect(workspaces()).toHaveLength(1);
    expect(activeWorkspaceId()).toBe("default");

    await deleteWorkspace("default");
    expect(workspaces()).toHaveLength(1);
    expect(activeWorkspaceId()).toBe(workspaces()[0].id);
    expect(activeWorkspaceId()).not.toBe("default");
  });

  it("restores parked sidebar references directly without stamping an id into the graph", async () => {
    const current = buildPersistedSession();
    const parked = {
      ...current,
      rightSidebar: true,
      rightSidebarItems: [{
        kind: "block" as const,
        uuid: "11111111-1111-4111-8111-111111111111",
        page: "Referenced page",
        pageKind: "page" as const,
      }],
    };
    vi.spyOn(backend(), "loadWorkspaces").mockResolvedValue(JSON.stringify({
      version: 1,
      activeId: "default",
      workspaces: [
        { id: "default", name: "One", blob: current },
        { id: "parked", name: "Parked", blob: parked },
      ],
    }));
    vi.spyOn(backend(), "saveWorkspaces").mockResolvedValue("durable");
    vi.spyOn(backend(), "saveSession").mockResolvedValue();
    await bindTestHost();
    const writes = spyPageWrites();

    await initializeWorkspaces();
    await switchWorkspace("parked");

    expect(rightSidebar()).toEqual(parked.rightSidebarItems);
    expect(await flushAll()).toBe(true);
    expectNoPageWrites(writes);
  });

  it("carries a registry entry this build cannot parse through every write instead of dropping it", async () => {
    const newer = { id: "newer", name: "From a newer Tine", blob: { futureShape: true, tabs: "??" } };
    vi.spyOn(backend(), "loadSession").mockResolvedValue(null);
    vi.spyOn(backend(), "loadWorkspaces").mockResolvedValue(JSON.stringify({
      version: 1,
      activeId: "default",
      workspaces: [{ id: "default", name: "", blob: buildPersistedSession() }, newer],
    }));
    const save = vi.spyOn(backend(), "saveWorkspaces").mockResolvedValue("durable");
    await initializeWorkspaces();
    expect(workspaces().map((workspace) => workspace.id)).toEqual(["default"]);

    await renameWorkspace("default", "Renamed");
    const written = JSON.parse(save.mock.calls[0][0]) as { workspaces: Array<{ id: string }> };
    expect(written.workspaces).toContainEqual(newer);
    expect(written.workspaces.map((workspace) => workspace.id)).toEqual(["default", "newer"]);

    await deleteWorkspace("default");
    const afterDelete = JSON.parse(save.mock.calls[1][0]) as { workspaces: Array<{ id: string }> };
    expect(afterDelete.workspaces).toContainEqual(newer);
  });
});
