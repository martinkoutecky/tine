import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { Show } from "solid-js";
import { backend } from "../interface/backend";
import { resetStore } from "../document";
import { setToasts, toasts } from "../toasts";
import { resetPaneLayoutToSingle } from "../navigation/panes";
import { buildPersistedSession } from "../navigation/session";
import {
  activeWorkspaceId,
  createWorkspace,
  initializeWorkspaces,
  resetWorkspacesForTest,
  workspaces,
} from "../workspaces";
import { WorkspaceSwitcher } from "./WorkspaceSwitcher";
import { installMainViewportLayout } from "../navigation/viewportClass";
import { openWorkspaceCreation, openWorkspaceMenu } from "../workspaceCreation";
import { setLeftSidebarOpen, sidebarOpen } from "../ui";

let dispose = () => {};

beforeEach(async () => {
  resetPaneLayoutToSingle({
    tabs: [{ history: [{ kind: "page", name: "Alpha page", pageKind: "page" }], pos: 0, pinned: false }],
    activeIndex: 0,
  });
  resetWorkspacesForTest();
  vi.spyOn(backend(), "loadWorkspaces").mockResolvedValue(JSON.stringify({
    version: 1,
    activeId: "default",
    workspaces: [{ id: "default", name: "Alpha", blob: buildPersistedSession() }],
  }));
  vi.spyOn(backend(), "saveWorkspaces").mockResolvedValue("durable");
  vi.spyOn(backend(), "saveSession").mockResolvedValue();
  await initializeWorkspaces();
  await createWorkspace("Beta");
});

afterEach(() => {
  dispose();
  dispose = () => {};
  document.body.innerHTML = "";
  resetWorkspacesForTest();
  vi.restoreAllMocks();
});

/** Whether the menu that is open belongs to this switcher. */
const opened = (switcher: HTMLElement) => switcher.querySelector("[aria-expanded]")!.getAttribute("aria-expanded") === "true";

describe("WorkspaceSwitcher", () => {
  it("GH #593 keeps the hover menu open across the pointer gap", () => {
    const host = document.createElement("div"); document.body.append(host);
    dispose = render(() => <WorkspaceSwitcher />, host);
    const root = host.querySelector<HTMLElement>("[data-workspace-switcher]")!;
    vi.useFakeTimers();
    try {
      root.dispatchEvent(new MouseEvent("mouseenter"));
      root.dispatchEvent(new MouseEvent("mouseleave"));
      vi.advanceTimersByTime(80);
      expect(document.querySelector(".workspace-quick-menu")).not.toBeNull();
      root.dispatchEvent(new MouseEvent("mouseenter"));
      vi.advanceTimersByTime(400);
      expect(document.querySelector(".workspace-quick-menu")).not.toBeNull();
      root.dispatchEvent(new MouseEvent("mouseleave"));
      vi.advanceTimersByTime(400);
      expect(document.querySelector(".workspace-quick-menu")).toBeNull();
    } finally { vi.useRealTimers(); }
  });
  it("does not delete the new graph's colliding workspace after an old confirmation", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    setToasts([]);
    dispose = render(() => <WorkspaceSwitcher />, host);
    let finish!: (confirmed: boolean) => void;
    vi.spyOn(backend(), "confirm").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    host.querySelector<HTMLButtonElement>(".workspace-switcher-btn")!.click();
    document.querySelector<HTMLButtonElement>('[aria-label="Delete Alpha"]')!.click();
    resetStore();
    resetWorkspacesForTest();
    await initializeWorkspaces();
    const save = vi.mocked(backend().saveWorkspaces);
    save.mockClear();
    finish(true);
    await Promise.resolve();
    await Promise.resolve();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(activeWorkspaceId()).toBe("default");
    expect(save).not.toHaveBeenCalled();
    expect(toasts()).toEqual([]);
  });

  it("reports the original delete write failure after a graph switch", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    setToasts([]);
    dispose = render(() => <WorkspaceSwitcher />, host);
    vi.spyOn(backend(), "confirm").mockResolvedValue(true);
    let rejectSave!: (reason: Error) => void;
    vi.mocked(backend().saveWorkspaces).mockImplementationOnce(() => new Promise((_, reject) => { rejectSave = reject; }));
    host.querySelector<HTMLButtonElement>(".workspace-switcher-btn")!.click();
    document.querySelector<HTMLButtonElement>('[aria-label="Delete Alpha"]')!.click();
    await vi.waitFor(() => expect(rejectSave).toBeTypeOf("function"));
    resetStore();
    rejectSave(Object.assign(new Error("workspace disk failed"), { family: "io" }));
    await vi.waitFor(() => expect(toasts().some((toast) => toast.message.includes("workspace disk failed"))).toBe(true));
  });

  it("renders the collapsed-sidebar fallback as the compact W icon button without a label or caret (GH #1024)", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    dispose = render(() => <><WorkspaceSwitcher compact /><div data-full><WorkspaceSwitcher /></div></>, host);

    const root = host.querySelector<HTMLElement>('[data-workspace-switcher-compact="true"]')!;
    expect(root.querySelector(".workspace-switcher-name")).toBeNull();
    expect(root.querySelector(".workspace-switcher-mark")?.textContent).toBe("W");
    expect(root.querySelector(".workspace-switcher-caret")).toBeNull();
    expect(root.querySelector("button")!.classList.contains("icon-btn")).toBe(true);
    // The labelled switcher keeps its own button and caret.
    const full = host.querySelector<HTMLElement>("[data-full] [data-workspace-switcher]")!;
    expect(full.querySelector(".workspace-switcher-btn .workspace-switcher-caret svg")).not.toBeNull();
    expect(full.querySelector(".icon-btn")).toBeNull();
  });

  it("offers hover quick-switch and a click menu with new, rename, and confirmed delete actions", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    dispose = render(() => <WorkspaceSwitcher />, host);
    const root = host.querySelector<HTMLElement>("[data-workspace-switcher]")!;
    const trigger = root.querySelector<HTMLButtonElement>(".workspace-switcher-btn")!;

    root.dispatchEvent(new MouseEvent("mouseenter", { bubbles: false }));
    expect(document.querySelector(".workspace-quick-menu")?.textContent).toContain("Alpha");
    expect(document.querySelector(".workspace-quick-menu")?.textContent).toContain("Beta");

    trigger.click();
    expect(trigger.getAttribute("aria-expanded")).toBe("true");
    expect(document.querySelector(".workspace-quick-menu")).toBeNull();
    const menu = document.querySelector<HTMLElement>(".workspace-menu")!;
    expect(menu.textContent).toContain("+ New workspace");
    expect(menu.textContent).toContain("Rename");
    expect(menu.textContent).toContain("Delete");

    menu.querySelector<HTMLButtonElement>('[aria-label="Rename Alpha"]')!.click();
    expect(menu.querySelector<HTMLInputElement>('[aria-label="Workspace name"]')?.value).toBe("Alpha");

    const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(true);
    menu.querySelector<HTMLButtonElement>('[aria-label="Delete Alpha"]')!.click();
    await vi.waitFor(() => expect(workspaces()).toHaveLength(1));
    expect(confirm).toHaveBeenCalledWith("Delete workspace “Alpha”?", { title: "Delete workspace", okLabel: "Delete workspace", cancelLabel: "Cancel" });
    expect(activeWorkspaceId()).not.toBe("default");
  });
  // Master GH #498: the name field was rendered under a keyed <Show> whose key
  // was the whole edit state, and every input event replaced that state, so each
  // keystroke rebuilt the <input>. Latin typing survives that; an IME
  // composition does not, because its element is destroyed mid-composition.
  it("keeps the same name field while the user types, so an IME composition survives", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    dispose = render(() => <WorkspaceSwitcher />, host);
    host.querySelector<HTMLButtonElement>(".workspace-switcher-btn")!.click();
    document.querySelector<HTMLButtonElement>(".workspace-new-btn")!.click();

    const field = document.querySelector<HTMLInputElement>(".workspace-edit-input")!;
    expect(field).not.toBeNull();
    field.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
    for (const typed of ["工", "工作", "工作区"]) {
      field.value = typed;
      field.dispatchEvent(new InputEvent("input", { bubbles: true, isComposing: true }));
      expect(document.querySelector(".workspace-edit-input")).toBe(field);
    }
    field.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "工作区" }));
    expect(field.value).toBe("工作区");
    const submit = document.querySelector<HTMLButtonElement>(".workspace-edit-form button[type=submit]")!;
    expect(submit.disabled).toBe(false);
  });

  it("#926: a customized toolbar beside an open sidebar gives New workspace to the sidebar once", () => {
    setLeftSidebarOpen(true);
    const bar = document.body.appendChild(document.createElement("div"));
    const sidebar = document.body.appendChild(document.createElement("div"));
    const d1 = render(() => <WorkspaceSwitcher compact />, bar);
    const d2 = render(() => <WorkspaceSwitcher />, sidebar);
    dispose = () => { d1(); d2(); };
    try {
      openWorkspaceCreation();
      expect(document.querySelectorAll("input")).toHaveLength(1);
      expect([opened(sidebar), opened(bar)]).toEqual([true, false]);
    } finally { setLeftSidebarOpen(false); }
  });

  it("#926: New workspace reveals the sidebar when the chosen toolbar switcher is in the menu", () => {
    setLeftSidebarOpen(false);
    const bar = document.body.appendChild(document.createElement("div"));
    const sidebar = document.body.appendChild(document.createElement("div"));
    const d1 = render(() => <WorkspaceSwitcher compact toolbarStyle={{ display: "none" }} />, bar);
    const d2 = render(() => <Show when={sidebarOpen()}><WorkspaceSwitcher /></Show>, sidebar);
    dispose = () => { d1(); d2(); };
    try {
      openWorkspaceCreation();
      expect(sidebarOpen()).toBe(true);
      expect(document.querySelectorAll("input")).toHaveLength(1);
      expect([opened(sidebar), opened(bar)]).toEqual([true, false]);
    } finally { setLeftSidebarOpen(false); }
  });

  it("#926: the overflow Workspaces action opens the existing picker without creating a workspace", () => {
    setLeftSidebarOpen(false);
    const bar = document.body.appendChild(document.createElement("div"));
    const sidebar = document.body.appendChild(document.createElement("div"));
    const d1 = render(() => <WorkspaceSwitcher compact toolbarStyle={{ display: "none" }} />, bar);
    const d2 = render(() => <Show when={sidebarOpen()}><WorkspaceSwitcher /></Show>, sidebar);
    dispose = () => { d1(); d2(); };
    try {
      openWorkspaceMenu();
      expect(sidebarOpen()).toBe(true);
      expect(document.querySelectorAll(".workspace-menu")).toHaveLength(1);
      expect([opened(sidebar), opened(bar)]).toEqual([true, false]);
      expect(document.querySelector("input")).toBeNull();
    } finally { setLeftSidebarOpen(false); }
  });

  it("#926: in drawer mode New workspace opens the left drawer and its switcher's form, not the hidden bar switcher's", async () => {
    const saved = Object.getOwnPropertyDescriptor(globalThis, "matchMedia");
    const query = { matches: true, media: "(max-width: 639px)", addEventListener() {}, removeEventListener() {} };
    Object.defineProperty(globalThis, "matchMedia", { configurable: true, value: () => query });
    const disposeMode = installMainViewportLayout();
    try {
      setLeftSidebarOpen(false);
      const bar = document.createElement("div"); document.body.append(bar);
      const drawer = document.createElement("div"); document.body.append(drawer);
      const d1 = render(() => <WorkspaceSwitcher compact />, bar);
      const d2 = render(() => <WorkspaceSwitcher />, drawer);
      dispose = () => { d1(); d2(); };
      openWorkspaceCreation();
      await Promise.resolve();
      expect(sidebarOpen()).toBe(true);
      expect(document.querySelectorAll("input")).toHaveLength(1);
      expect([opened(drawer), opened(bar)]).toEqual([true, false]);
    } finally {
      setLeftSidebarOpen(false);
      disposeMode();
      if (saved) Object.defineProperty(globalThis, "matchMedia", saved);
      else delete (globalThis as { matchMedia?: unknown }).matchMedia;
    }
  });
});
