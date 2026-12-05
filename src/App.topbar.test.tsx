import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { App } from "./App";
import { backend } from "./backend";
import { setLeftSidebarOpen } from "./ui";
import { closeShareDialog, shareTarget } from "./shareState";
import { mainPaneRouter, resetTabsToJournals, tabRoute } from "./navigation/router";
import type { Route } from "./routeTypes";
import { applySidebarSession, rightSidebar } from "./ui";
import { appNow, journalTitle, localDayKey } from "./journal";
import { saveToolbarChoice } from "./toolbarChoice";
import { layoutPaneIds, paneRouter, resetPaneLayoutToSingle } from "./navigation/panes";
import { firstLoadDone, setFirstLoadDone } from "./graphSession";

let dispose = () => {};

function mockToday() {
  const now = appNow(), day = localDayKey(now), name = journalTitle(now), path = "journals/topbar-today.md";
  vi.spyOn(backend(), "journalDay").mockResolvedValue({ page: { name, title: name, id: path, day,
    kind: "journal", rev: "disk", pre_block: null, blocks: [] }, journal: { day, proposed: false, unreadable: null } });
  return { kind: "page", name, pageKind: "journal", day, path };
}

async function loadProject(host: HTMLElement) {
  const api = backend();
  const read = api.getPage.bind(api);
  vi.spyOn(api, "getPage").mockImplementation(async (name, kind) => name === "Project"
    ? { id: "pages/Project.md", name, title: name, kind: "page", rev: "disk", pre_block: null, blocks: [] }
    : read(name, kind));
  setFirstLoadDone(false);
  dispose = render(() => <App />, host);
  await vi.waitFor(() => expect(firstLoadDone()).toBe(true));
  mainPaneRouter.openPageTarget({ name: "Project", pageKind: "page" }, { inPlace: true });
  return mainPaneRouter.route();
}

afterEach(() => {
  dispose();
  dispose = () => {};
  saveToolbarChoice(null);
  setLeftSidebarOpen(true);
  applySidebarSession({ right: false, items: [] });
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });
  resetTabsToJournals();
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

describe("topbar workspace placement", () => {
  it.each(["button", "overflow"])("GH #740: Shift-click Journals in the %s opens today beside the current page", async (surface) => {
    const target = mockToday();
    const host = document.body.appendChild(document.createElement("div"));
    if (surface === "overflow") saveToolbarChoice({ bar: ["settings"], menu: ["journals", "calendar", "share", "theme", "right-sidebar", "workspaces"] });
    const before = await loadProject(host);
    if (surface === "overflow") host.querySelector<HTMLButtonElement>("[data-topbar-overflow-trigger]")!.click();
    const journals = host.querySelector<HTMLElement>(surface === "button"
      ? 'header.topbar button[title="Journals"]'
      : '[data-topbar-overflow-action="journals"]')!;
    journals.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: true }));
    await vi.waitFor(() => expect(rightSidebar()).toContainEqual(expect.objectContaining(target)));
    expect(mainPaneRouter.route()).toEqual(before);

    // The ordinary click/tap still opens the multi-day feed.
    if (surface === "overflow") host.querySelector<HTMLButtonElement>("[data-topbar-overflow-trigger]")!.click();
    host.querySelector<HTMLElement>(surface === "button"
      ? 'header.topbar button[title="Journals"]'
      : '[data-topbar-overflow-action="journals"]')!.click();
    expect(mainPaneRouter.route()).toMatchObject({ kind: "journals" });
  });

  // GH #1050: the toolbar button and the overflow row hand Ctrl/Cmd, middle-click and Alt to the Journals helper
  // (its cases are in journalsNavigation.test.ts): the feed opens like a page link and the page stays.
  it.each([
    ["button", "Ctrl", { ctrlKey: true }, "background"],
    ["button", "middle", { button: 1 }, "background"],
    ["button", "Alt", { altKey: true }, "pane"],
    ["overflow", "Ctrl", { ctrlKey: true }, "background"],
    ["overflow", "middle", { button: 1 }, "background"],
    ["overflow", "Alt", { altKey: true }, "pane"],
  ] as const)("GH #1050: %s %s-click Journals opens the feed like a page link", async (surface, gesture, init, destination) => {
    const host = document.body.appendChild(document.createElement("div"));
    if (surface === "overflow") saveToolbarChoice({ bar: ["settings"], menu: ["journals", "calendar", "share", "theme", "right-sidebar", "workspaces"] });
    const project: Route = { kind: "page", name: "Project", pageKind: "page" };
    resetPaneLayoutToSingle({ tabs: [{ history: [project], pos: 0, pinned: false }], activeIndex: 0 });
    dispose = render(() => <App />, host);
    if (surface === "overflow") host.querySelector<HTMLButtonElement>("[data-topbar-overflow-trigger]")!.click();
    const journals = host.querySelector<HTMLElement>(surface === "button"
      ? 'header.topbar button[title="Journals"]'
      : '[data-topbar-overflow-action="journals"]')!;
    const down = new MouseEvent("mousedown", { bubbles: true, cancelable: true, ...init });
    journals.dispatchEvent(down);
    journals.dispatchEvent(new MouseEvent(gesture === "middle" ? "auxclick" : "click", { bubbles: true, cancelable: true, ...init }));
    if (gesture === "middle") expect(down.defaultPrevented).toBe(true);
    expect(paneRouter("main").route()).toEqual(project);
    if (destination === "background") expect(paneRouter("main").tabs().map(tabRoute)).toEqual([project, { kind: "journals" }]);
    else expect(paneRouter(layoutPaneIds()[1]).route()).toEqual({ kind: "journals" });
  });

  it.each([
    ["button", { shiftKey: true }], ["button", { shiftKey: true, altKey: true }], ["button", { shiftKey: true, ctrlKey: true }],
    ["overflow", { shiftKey: true }], ["overflow", { shiftKey: true, altKey: true }], ["overflow", { shiftKey: true, ctrlKey: true }],
  ] as const)("GH #1050: a Shift mousedown on Journals in the %s keeps its default", async (surface, init) => {
    const host = document.body.appendChild(document.createElement("div"));
    if (surface === "overflow") saveToolbarChoice({ bar: ["settings"], menu: ["journals", "calendar", "share", "theme", "right-sidebar", "workspaces"] });
    dispose = render(() => <App />, host);
    if (surface === "overflow") host.querySelector<HTMLButtonElement>("[data-topbar-overflow-trigger]")!.click();
    const down = new MouseEvent("mousedown", { bubbles: true, cancelable: true, ...init });
    host.querySelector<HTMLElement>(surface === "button"
      ? 'header.topbar button[title="Journals"]'
      : '[data-topbar-overflow-action="journals"]')!.dispatchEvent(down);
    expect(down.defaultPrevented).toBe(false);
  });

  it.each(["button", "overflow"])("GH #1050: Shift+Alt-click Journals in the %s still opens today beside the page", async (surface) => {
    const target = mockToday();
    const host = document.body.appendChild(document.createElement("div"));
    if (surface === "overflow") saveToolbarChoice({ bar: ["settings"], menu: ["journals", "calendar", "share", "theme", "right-sidebar", "workspaces"] });
    const before = await loadProject(host);
    if (surface === "overflow") host.querySelector<HTMLButtonElement>("[data-topbar-overflow-trigger]")!.click();
    host.querySelector<HTMLElement>(surface === "button"
      ? 'header.topbar button[title="Journals"]'
      : '[data-topbar-overflow-action="journals"]')!
      .dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: true, altKey: true }));
    await vi.waitFor(() => expect(rightSidebar()).toContainEqual(expect.objectContaining(target)));
    expect(mainPaneRouter.route()).toEqual(before);
    expect(layoutPaneIds()).toEqual(["main"]);
  });

  it("puts the full workspace switcher in the sidebar and only mounts a compact fallback while it is closed", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    setLeftSidebarOpen(true);
    dispose = render(() => <App />, host);

    const sidebarSwitcher = await vi.waitFor(() => {
      const switcher = host.querySelector<HTMLElement>("[data-workspace-switcher-sidebar] [data-workspace-switcher]");
      expect(switcher).not.toBeNull();
      return switcher!;
    });
    const topbar = host.querySelector<HTMLElement>("header.topbar")!;
    expect(sidebarSwitcher.closest(".left-sidebar-scroll")).not.toBeNull();
    expect(topbar.querySelector("[data-workspace-switcher]")).toBeNull();

    setLeftSidebarOpen(false);
    await vi.waitFor(() => expect(topbar.querySelector('[data-workspace-switcher-compact="true"]')).not.toBeNull());
    expect(host.querySelector("[data-workspace-switcher-sidebar] [data-workspace-switcher]")).toBeNull();
  });

  // GH #1024: in the toolbar the Workspace control is one of the grey icon buttons, without a caret; the
  // sidebar's labelled switcher keeps its caret.
  it.each(["fallback", "chosen"])("draws the %s toolbar Workspace control as an icon button without a caret", async (mount) => {
    const host = document.body.appendChild(document.createElement("div"));
    if (mount === "chosen") saveToolbarChoice({ bar: ["workspaces", "settings"], menu: ["journals", "calendar", "share", "theme", "right-sidebar"] });
    setLeftSidebarOpen(mount === "chosen");
    dispose = render(() => <App />, host);
    const control = await vi.waitFor(() => {
      const found = host.querySelector<HTMLElement>('header.topbar [data-workspace-switcher-compact="true"]');
      expect(found).not.toBeNull();
      return found!;
    });
    const button = control.querySelector<HTMLButtonElement>("button[aria-haspopup='menu']")!;
    expect(button.classList.contains("icon-btn")).toBe(true);
    expect(button.getAttribute("aria-label")).toMatch(/workspace/i);
    expect(control.querySelector(".workspace-switcher-caret")).toBeNull();
    expect(button.querySelector(".workspace-switcher-mark")?.textContent).toBe("W");
    if (mount === "chosen") expect(host.querySelector("[data-workspace-switcher-sidebar] .workspace-switcher-caret")).not.toBeNull();
  });

  it("shares the page in view from the topbar, and is disabled when no page is open", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    resetTabsToJournals();
    dispose = render(() => <App />, host);
    try {
      const button = await vi.waitFor(() => {
        const found = host.querySelector<HTMLButtonElement>("header.topbar .topbar-share");
        expect(found).not.toBeNull();
        return found!;
      });
      expect(button.disabled, "the journals feed is not a page").toBe(true);

      mainPaneRouter.openPageTarget({ name: "Project", pageKind: "page" }, { inPlace: true });
      await vi.waitFor(() => expect(button.disabled).toBe(false));
      button.click();
      expect(shareTarget()).toEqual({ page: "Project" });
    } finally {
      closeShareDialog();
      resetTabsToJournals();
    }
  });
});
