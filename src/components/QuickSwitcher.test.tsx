import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { QuickSwitcher } from "./QuickSwitcher";
import { closeSwitcher, installPaneTracker, openCommandPalette, openSwitcher, rightSidebar, setRecentPages, setRightSidebar, setRightSidebarOpen } from "../ui";
import { pageInventoryRev } from "../graphSession";
import { toasts } from "../toasts";
import { tabRoute } from "../navigation/router";
import { backend } from "../backend";
import { pinyinMatchingEnabled, setPinyinMatchingEnabled } from "../launcherRanking";
import { closePane, focusPane, focusedPaneId, layoutPaneIds, paneRouter, resetPaneLayoutToSingle, setFocusedPaneId, splitPane } from "../navigation/panes";
import { resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import type { PageRead } from "../types";
import { bindTestHost, submittedPages } from "../document/host/wiring.test.support";
import { setActiveLocale } from "../i18n";
import * as keybindings from "../keybindings";
import { changeCodeWrapping, codeWrapping } from "../codeDisplay";
import { current as currentRouter } from "../navigation";
import { loadBrowserCore } from "../browserCore";
import { refreshPageIndex, resetPageIndex } from "../pageIndex";

afterEach(() => {
  closeSwitcher();
  setPinyinMatchingEnabled(false);
  setRecentPages([]);
  setRightSidebar([]);
  setRightSidebarOpen(false);
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });
  resetStore();
  document.body.innerHTML = "";
});

describe("QuickSwitcher search syntax help", () => {
  it("carries comment membership into root, reply and body palette rows", async () => {
    await bindTestHost();
    const search = vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
      hits: ["root", "reply", "body"].map(id => ({ entity: "block" as const, page: "Notes", kind: "page" as const,
        block: { id, raw: `needle ${id}`, children: [], collapsed: false, breadcrumb: ["Host"] },
        display_text: `needle ${id}`, evidence: [], is_comment: id !== "body" })),
      diagnostics: [], explanation: { branches: [] }, cancelled: false,
    });
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    try {
      openSwitcher({ mode: "content" });
      const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
      input.value = "needle"; input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      await vi.waitFor(() => expect(root.querySelectorAll(".block-result")).toHaveLength(3));
      for (const row of root.querySelectorAll(".block-result")) {
        expect(row.querySelector(".switcher-kind")?.textContent).toBe(row.textContent?.includes("needle body") ? "block" : "comment");
        expect(row.textContent).toContain("Notes › Host");
      }
    } finally { dispose(); search.mockRestore(); }
  });
  it.each(["mouse", "touch", "pen"].flatMap(pointerType =>
    ["page", "block", "create"].map(kind => ({ pointerType, kind }))))(
    "opens a $kind row in the focused split through $pointerType input", async ({ pointerType, kind }) => {
      await bindTestHost();
      const name = kind === "create" ? `Fresh pointer page ${pointerType}` : "Alpha";
      const search = vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
        hits: kind === "block" ? [{ entity: "block", page: name, kind: "page", path: `pages/${name}.md`,
          block: { id: "pointer-block", raw: "Pointer block", children: [], collapsed: false },
          display_text: "Pointer block", evidence: [], match_class: "body_evidence" }] : [],
        diagnostics: [], explanation: { branches: [] }, cancelled: false,
      });
      const save = vi.spyOn(backend(), "pageSubmit");
      const pane = splitPane("main", "row")!;
      setFocusedPaneId(pane);
      setRecentPages([{ name: "Alpha", kind: "page", path: "pages/Alpha.md" }]);
      const stopTracking = installPaneTracker();
      const root = document.createElement("div"); document.body.append(root);
      const dispose = render(() => <QuickSwitcher />, root);
      try {
        openSwitcher(kind === "page" ? { mode: "pages" } : kind === "block" ? { mode: "content" } : undefined);
        if (kind !== "page") {
          const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
          input.value = kind === "create" ? name : "Pointer block";
          input.dispatchEvent(new InputEvent("input", { bubbles: true }));
        }
        const row = await vi.waitFor(() => {
          const row = [...root.querySelectorAll<HTMLElement>(".switcher-row")].find(row =>
            kind === "create" ? row.textContent?.includes(`Create page: ${name}`) :
            kind === "block" ? row.classList.contains("block-result") : row.textContent?.includes(name));
          expect(row).toBeDefined();
          return row!;
        });
        row.dispatchEvent(new PointerEvent("pointerdown", {
          bubbles: true, cancelable: true, button: 0, pointerId: 1, isPrimary: true, pointerType,
        }));
        row.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
        row.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, pointerId: 1, pointerType }));
        row.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
        row.dispatchEvent(new MouseEvent("click", { bubbles: true, button: 0 }));
        await vi.waitFor(() => expect(paneRouter(pane).route()).toMatchObject({ kind: "page", name }));
        expect(paneRouter("main").route()).toEqual({ kind: "journals" });
        expect(focusedPaneId()).toBe(pane);
        expect(root.querySelector(".switcher-input")).toBeNull();
        if (kind === "create") expect(save).toHaveBeenCalledTimes(1);
      } finally { stopTracking(); dispose(); search.mockRestore(); save.mockRestore(); }
    });
  it.each(["mouse", "touch", "pen"])("keeps the focused split when a %s press runs a palette row", async (pointerType) => {
    const pane = splitPane("main", "row")!;
    setFocusedPaneId(pane);
    const stopTracking = installPaneTracker();
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    const before = codeWrapping();
    try {
      openCommandPalette();
      const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
      input.value = "Toggle code block wrap";
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      const row = await vi.waitFor(() => {
        const row = root.querySelector<HTMLElement>(".switcher-row");
        expect(row?.textContent).toContain("Toggle code block wrap");
        return row!;
      });
      row.dispatchEvent(new PointerEvent("pointerdown", {
        bubbles: true, cancelable: true, button: 0, pointerId: 1, isPrimary: true, pointerType,
      }));
      row.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
      row.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, pointerId: 1, pointerType }));
      row.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
      row.dispatchEvent(new MouseEvent("click", { bubbles: true, button: 0 }));
      expect(codeWrapping()).toBe(!before);
      expect(root.querySelector(".switcher-input")).toBeNull();
      expect(focusedPaneId()).toBe(pane);
    } finally { stopTracking(); dispose(); changeCodeWrapping(before); }
  });
  it.each(["mouse", "touch", "pen", "keyboard"])("runs a command once through the %s activation sequence", async (inputKind) => {
    const run = vi.fn();
    const commands = vi.spyOn(keybindings, "paletteCommands").mockReturnValue([
      { id: "test/pointer", label: "Pointer command", english: "Pointer command", binding: "", run },
    ]);
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    try {
      openCommandPalette();
      const row = await vi.waitFor(() => {
        const row = root.querySelector<HTMLElement>(".switcher-row");
        expect(row?.textContent).toContain("Pointer command");
        return row!;
      });
      if (inputKind === "keyboard") {
        root.querySelector(".switcher-input")!.dispatchEvent(new KeyboardEvent("keydown", {
          key: "Enter", bubbles: true, cancelable: true,
        }));
      } else {
        const pointer = (type: string) => new PointerEvent(type, {
          bubbles: true, cancelable: true, button: 0, pointerId: 1, isPrimary: true, pointerType: inputKind,
        });
        // A normal tap includes compatibility mouse events. A pane-focus
        // change must not detach the row before mousedown reaches delegation.
        expect(row.dispatchEvent(pointer("pointerdown"))).toBe(true);
        row.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
        row.dispatchEvent(pointer("pointerup"));
        row.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
        row.dispatchEvent(new MouseEvent("click", { bubbles: true, button: 0 }));
      }
      expect(run).toHaveBeenCalledTimes(1);
      expect(root.querySelector(".switcher-input")).toBeNull();
    } finally { dispose(); commands.mockRestore(); }
  });
  it.each(["main", "sidebar", "background"])("opens a page-property search hit as its owning page in %s", async (destination) => {
    vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
      hits: [{ entity: "block", page: "Property Host", kind: "page", path: "pages/Property Host.md",
        block: { id: "page-property:Page:property host", raw: "reviewer:: Avery", page_property: true, children: [], collapsed: false },
        display_text: "reviewer:: Avery", evidence: [{ clause_id: 1, field: "visible_content", mode: "contains", spans: [{ start: 11, end: 16 }] }],
        match_class: "body_evidence" }],
      diagnostics: [], explanation: { branches: [] }, cancelled: false,
    });
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    try {
      openSwitcher();
      const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
      input.value = "Avery";
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      const row = await vi.waitFor(() => {
        const row = root.querySelector<HTMLElement>(".switcher-row.block-result");
        expect(row?.querySelector("mark")?.textContent).toBe("Avery");
        return row!;
      });
      row.dispatchEvent(new MouseEvent("mousemove", { bubbles: true }));
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", shiftKey: destination === "sidebar", ctrlKey: destination === "background", bubbles: true, cancelable: true }));
      if (destination === "sidebar") {
        await vi.waitFor(() => expect(rightSidebar()).toEqual([{ kind: "page", name: "Property Host", pageKind: "page", path: "pages/Property Host.md" }]));
      } else if (destination === "main") {
        expect(currentRouter().route()).toEqual({ kind: "page", name: "Property Host", pageKind: "page", path: "pages/Property Host.md" });
      } else {
        expect(currentRouter().tabs().some(tab => {
          const target = tabRoute(tab);
          return target?.kind === "page" && target.name === "Property Host" && !target.block;
        })).toBe(true);
      }
    } finally { dispose(); }
  });
  it("finds command palette rows by their shown Chinese label and English original (GH #107)", async () => {
    await setActiveLocale("zh-CN");
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    try {
      openCommandPalette();
      const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
      for (const query of ["搜索", "Search"]) {
        input.value = query;
        input.dispatchEvent(new InputEvent("input", { bubbles: true }));
        await vi.waitFor(() => expect([...root.querySelectorAll(".switcher-row")]
          .some(row => row.textContent?.includes("打开搜索标签页"))).toBe(true));
      }
    } finally { dispose(); await setActiveLocale("en"); }
  });
  it("GH #151 shows Pinyin page hits and refetches when the device setting turns off", async () => {
    setPinyinMatchingEnabled(true);
    const search = vi.spyOn(backend(), "runGraphSearch").mockImplementation(async (...args) => ({
      hits: args[8] ? [{ entity: "page" as const, page: { name: "北京", kind: "page" as const,
        path: "pages/北京.md", date_key: null }, display_text: "北京", evidence: [], score: 200,
        match_class: "transliteration" as const }] : [],
      diagnostics: [], explanation: { branches: [] }, cancelled: false,
    }));
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher({ mode: "pages" });
    const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
    input.value = "bj"; input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => expect(root.querySelector(".switcher-row")?.textContent).toContain("北京"));
    expect(search.mock.calls.at(-1)?.[8]).toBe(true);
    setPinyinMatchingEnabled(false);
    expect(root.querySelector(".switcher-row")?.textContent ?? "").not.toContain("北京");
    await vi.waitFor(() => {
      expect(search.mock.calls.at(-1)?.[8]).toBe(false);
      expect(root.querySelector(".switcher-row")?.textContent ?? "").not.toContain("北京");
    });
    expect(pinyinMatchingEnabled()).toBe(false);
    dispose(); search.mockRestore();
  });
  it("GH #663 switches an open current-page search to unrestricted page-name search", async () => {
    resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name: "Origin", pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
    const search = vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({ hits: [], diagnostics: [], explanation: { branches: [] }, cancelled: false });
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher({ mode: "current-page" });
    const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
    input.value = "needle"; input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => expect(search.mock.calls.at(-1)?.[5]).toMatchObject({ name: "Origin" }));
    openSwitcher({ mode: "pages" });
    await vi.waitFor(() => {
      expect(search.mock.calls.at(-1)?.[1]).toBe(100);
      expect(search.mock.calls.at(-1)?.[5]).toBeUndefined();
    });
    openSwitcher({ mode: "current-page" });
    await vi.waitFor(() => expect(search.mock.calls.at(-1)?.[5]).toMatchObject({ name: "Origin" }));
    dispose(); search.mockRestore();
  });
  it.each(["pages", "content"] as const)("GH #663 limits %s search to the requested result kind", async (mode) => {
    const search = vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({ hits: [], diagnostics: [], explanation: { branches: [] }, cancelled: false });
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher({ mode } as Parameters<typeof openSwitcher>[0]);
    const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
    input.value = "needle";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => expect(search).toHaveBeenCalled());
    const call = search.mock.calls.at(-1)!;
    expect(call[mode === "pages" ? 2 : 1]).toBe(0);
    expect(root.textContent).not.toContain("Create page:");
    expect(root.textContent).not.toContain("Commands");
    dispose(); search.mockRestore();
  });
  it("Ctrl-click opens a result in a background tab and keeps Search open", async () => {
    setRecentPages([{ name: "Clickable", kind: "page", path: "pages/Clickable.md" }]);
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    await vi.waitFor(() => expect(root.querySelector(".switcher-row")).not.toBeNull());
    root.querySelector<HTMLElement>(".switcher-row")!.dispatchEvent(new MouseEvent("mousedown", {
      button: 0, ctrlKey: true, bubbles: true, cancelable: true,
    }));
    expect(currentRouter().tabs()).toHaveLength(2);
    expect(root.querySelector(".switcher-overlay")).not.toBeNull();
    dispose();
  });
  // GH #463 (master 60d157037): the keyboard half of the Ctrl/Cmd-click
  // contract above. Ctrl/Cmd+Enter on the highlighted page row opens it in a
  // background tab and keeps Search open; plain Enter still navigates in place.
  it.each([
    ["Ctrl", { ctrlKey: true }],
    ["Command", { metaKey: true }],
  ] as const)("%s+Enter opens the highlighted result in a background tab (GH #463)", async (_label, modifier) => {
    setRecentPages([{ name: "Keyed", kind: "page", path: "pages/Keyed.md" }]);
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    await vi.waitFor(() => expect(root.querySelector(".switcher-row")).not.toBeNull());
    root.querySelector<HTMLInputElement>(".switcher-input")!.dispatchEvent(new KeyboardEvent("keydown", {
      key: "Enter", ...modifier, bubbles: true, cancelable: true,
    }));
    await vi.waitFor(() => expect(currentRouter().tabs()).toHaveLength(2));
    expect(currentRouter().route()).toMatchObject({ kind: "journals" });
    expect(root.querySelector(".switcher-overlay")).not.toBeNull();
    dispose();
  });
  it("plain Enter still navigates in place and closes Search (GH #463 control)", async () => {
    setRecentPages([{ name: "Keyed", kind: "page", path: "pages/Keyed.md" }]);
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    await vi.waitFor(() => expect(root.querySelector(".switcher-row")).not.toBeNull());
    root.querySelector<HTMLInputElement>(".switcher-input")!.dispatchEvent(new KeyboardEvent("keydown", {
      key: "Enter", bubbles: true, cancelable: true,
    }));
    await vi.waitFor(() => expect(root.querySelector(".switcher-overlay")).toBeNull());
    expect(currentRouter().tabs()).toHaveLength(1);
    expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Keyed" });
    dispose();
  });
  it("opens an existing written day from a provisional Create row", async () => {
    await bindTestHost();
    const name = "2026-10-26";
    const resolve = vi.spyOn(backend(), "resolvePage");
    const journal: PageRead = {
      name: "Oct 26th, 2026", title: "Oct 26th, 2026", kind: "journal", id: "journals/2026_10_26.md", pre_block: null, blocks: [],
    };
    const named = vi.spyOn(backend(), "getPage").mockResolvedValue(journal);
    const exactRead = vi.spyOn(backend(), "getPageByPath");
    vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
      hits: [], diagnostics: [], explanation: { branches: [] }, cancelled: false,
    });
    const root = document.body.appendChild(document.createElement("div"));
    const dispose = render(() => <QuickSwitcher />, root);
    try {
      openSwitcher();
      const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
      input.value = name;
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      await vi.waitFor(() => expect(root.textContent).toContain(`Create page: ${name}`));
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
      await vi.waitFor(() => expect(currentRouter().route()).toMatchObject({
        kind: "page", name: journal.name, pageKind: "journal", path: journal.id,
      }));
      expect(resolve).toHaveBeenCalledExactlyOnceWith(name, "page");
      expect(named).toHaveBeenCalledExactlyOnceWith(name, "journal");
      expect(exactRead).not.toHaveBeenCalled();
    } finally { dispose(); resolve.mockRestore(); named.mockRestore(); exactRead.mockRestore(); }
  });

  it.each(
    ["Launch Day", "Milestone", "Projects/First"].flatMap(name =>
      (["here", "other", "new split"] as const).map(where => ({ name, where }))),
  )(
  "opens the journal for a provisional Create of $name in $where", async ({ name, where }) => {
    await bindTestHost();
    const { BrowserGraph } = await loadBrowserCore();
    const path = "journals/2026_11_02.md";
    const graph = new BrowserGraph([path], [new TextEncoder().encode("alias:: Launch Day, Milestone, [[Projects/First]]\n\n- Journal body")]);
    const inventory = vi.spyOn(backend(), "pageInventory")
      .mockResolvedValue({ ...JSON.parse(graph.page_inventory_json()), rev: "1" });
    await refreshPageIndex();
    const resolve = vi.spyOn(backend(), "resolvePage")
      .mockImplementation(async (name, kind) => JSON.parse(graph.resolve_page_json(name, kind === "journal")));
    const read = vi.spyOn(backend(), "getPage")
      .mockImplementation(async (name, kind) => JSON.parse(graph.get_page_json(name, kind === "journal")));
    const exactRead = vi.spyOn(backend(), "getPageByPath")
      .mockImplementation(async path => JSON.parse(graph.get_page_by_path_json(path)).page);
    const save = vi.spyOn(backend(), "pageSubmit");
    const openFile = vi.spyOn(backend(), "pageOpen");
    const search = vi.spyOn(backend(), "runGraphSearch").mockImplementation(() => new Promise(() => {}));
    const split = where === "new split" ? splitPane("main", "row", { focusNew: false })! : undefined;
    const root = document.body.appendChild(document.createElement("div"));
    const dispose = render(() => <QuickSwitcher />, root);
    try {
      openSwitcher(split ? { mode: "embryo", paneId: split } : undefined);
      const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
      input.value = name;
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      await vi.waitFor(() => expect(root.textContent).toContain(`Create page: ${name}`));
      input.dispatchEvent(new KeyboardEvent("keydown", {
        key: "Enter", altKey: where === "other", bubbles: true, cancelable: true,
      }));
      await vi.waitFor(() => {
        const pane = where === "here" ? "main" : layoutPaneIds().find(id => id !== "main");
        expect(pane && paneRouter(pane).route()).toMatchObject({
          kind: "page", name: "Nov 2nd, 2026", pageKind: "journal", path,
        });
      });
      expect(resolve).toHaveBeenCalledExactlyOnceWith(name, "page");
      expect(exactRead).toHaveBeenCalledExactlyOnceWith(path);
      expect(read).not.toHaveBeenCalled();
      expect(openFile).not.toHaveBeenCalled();
      expect(save).not.toHaveBeenCalled();
    } finally {
      dispose();
      search.mockRestore(); openFile.mockRestore(); save.mockRestore(); exactRead.mockRestore(); read.mockRestore(); resolve.mockRestore();
      inventory.mockRestore();
      resetPageIndex();
      graph.free();
    }
  });

  it.each(
    (["stale journal alias", "cold date alias"] as const).flatMap(state =>
      (["here", "other", "new split"] as const).map(where => ({ state, where }))),
  )("opens the owner from provisional Create with a $state in $where", async ({ state, where }) => {
    await bindTestHost();
    const { BrowserGraph } = await loadBrowserCore();
    const stale = state === "stale journal alias";
    const name = stale ? "Launch Day" : "2026-02-11";
    const path = "pages/Owner.md";
    const encode = (text: string) => new TextEncoder().encode(text);
    const graph = new BrowserGraph([path], [encode(`alias:: ${name}\n\n- Owner body`)]);
    // The held inventory can still describe the former owner. A cold named
    // journal read sees only file claims while the ordinary resolver waits.
    const early = stale
      ? new BrowserGraph(["journals/2026_11_02.md"], [encode(`alias:: ${name}\n\n- Former owner`)])
      : new BrowserGraph([path], [encode("- Owner body")]);
    let publish!: () => void;
    const publication = new Promise<void>(resolve => { publish = resolve; });
    const inventory = vi.spyOn(backend(), "pageInventory")
      .mockResolvedValue({ ...JSON.parse(early.page_inventory_json()), rev: "1" });
    if (stale) await refreshPageIndex();
    const resolve = vi.spyOn(backend(), "resolvePage").mockImplementation(async (name, kind) => {
      await publication;
      return JSON.parse(graph.resolve_page_json(name, kind === "journal"));
    });
    const read = vi.spyOn(backend(), "getPage").mockImplementation(async (name, kind) =>
      JSON.parse((stale ? graph : early).get_page_json(name, kind === "journal")));
    const exactRead = vi.spyOn(backend(), "getPageByPath").mockImplementation(async path =>
      JSON.parse(graph.get_page_by_path_json(path)).page);
    const save = vi.spyOn(backend(), "pageSubmit");
    const openFile = vi.spyOn(backend(), "pageOpen");
    const search = vi.spyOn(backend(), "runGraphSearch").mockImplementation(() => new Promise(() => {}));
    const split = where === "new split" ? splitPane("main", "row", { focusNew: false })! : undefined;
    const root = document.body.appendChild(document.createElement("div"));
    const dispose = render(() => <QuickSwitcher />, root);
    try {
      openSwitcher(split ? { mode: "embryo", paneId: split } : undefined);
      const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
      input.value = name;
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      await vi.waitFor(() => expect(root.textContent).toContain(`Create page: ${name}`));
      input.dispatchEvent(new KeyboardEvent("keydown", {
        key: "Enter", altKey: where === "other", bubbles: true, cancelable: true,
      }));
      publish();
      await vi.waitFor(() => {
        const pane = where === "here" ? "main" : layoutPaneIds().find(id => id !== "main");
        expect(pane && paneRouter(pane).route()).toMatchObject({
          kind: "page", name: "Owner", pageKind: "page", path,
        });
      });
      expect(openFile).not.toHaveBeenCalled();
      expect(save).not.toHaveBeenCalled();
      expect(resolve).toHaveBeenCalledExactlyOnceWith(name, "page");
      expect(exactRead).toHaveBeenCalledExactlyOnceWith(path);
      expect(read).not.toHaveBeenCalled();
    } finally {
      dispose();
      search.mockRestore(); openFile.mockRestore(); save.mockRestore(); exactRead.mockRestore(); read.mockRestore(); resolve.mockRestore();
      inventory.mockRestore();
      resetPageIndex();
      graph.free();
      early.free();
    }
  });

  it("creates a name whose journal alias is gone as an ordinary page while the held row is stale", async () => {
    await bindTestHost();
    const { BrowserGraph } = await loadBrowserCore();
    const name = "Launch Day";
    const encode = (text: string) => new TextEncoder().encode(text);
    const journalPath = "journals/2026_11_02.md";
    const early = new BrowserGraph([journalPath], [encode(`alias:: ${name}\n\n- Former owner`)]);
    const graph = new BrowserGraph([journalPath], [encode("- No alias now")]);
    const inventory = vi.spyOn(backend(), "pageInventory")
      .mockResolvedValue({ ...JSON.parse(early.page_inventory_json()), rev: "1" });
    await refreshPageIndex();
    const resolve = vi.spyOn(backend(), "resolvePage").mockImplementation(async (name, kind) =>
      JSON.parse(graph.resolve_page_json(name, kind === "journal")));
    const save = vi.spyOn(backend(), "pageSubmit");
    // After the save the named read finds the new ordinary file.
    const read = vi.spyOn(backend(), "getPage").mockImplementation(async (name, kind) =>
      save.mock.calls.length && kind === "page"
        ? { name, title: name, kind: "page", id: `pages/${name}.md`, pre_block: null, blocks: [] }
        : JSON.parse(graph.get_page_json(name, kind === "journal")));
    const search = vi.spyOn(backend(), "runGraphSearch").mockImplementation(() => new Promise(() => {}));
    const root = document.body.appendChild(document.createElement("div"));
    const dispose = render(() => <QuickSwitcher />, root);
    try {
      openSwitcher();
      const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
      input.value = name;
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      await vi.waitFor(() => expect(root.textContent).toContain(`Create page: ${name}`));
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
      await vi.waitFor(() => expect(save).toHaveBeenCalledTimes(1));
      await vi.waitFor(() => expect(paneRouter("main").route()).toMatchObject({
        kind: "page", name, pageKind: "page", path: `pages/${name}.md`,
      }));
      expect(JSON.stringify(save.mock.calls[0])).not.toContain('"journal"');
    } finally {
      dispose();
      search.mockRestore(); save.mockRestore(); read.mockRestore(); resolve.mockRestore(); inventory.mockRestore();
      resetPageIndex();
      graph.free();
      early.free();
    }
  });

  it("does not create or navigate to a page after its resolve finishes in another graph (I-20)", async () => {
    let finish!: (result: { kind: "absent"; id: string }) => void;
    const resolve = vi.spyOn(backend(), "resolvePage").mockImplementationOnce(() =>
      new Promise((done) => { finish = done; })
    );
    await bindTestHost();
    const save = vi.spyOn(backend(), "pageSubmit");
    const open = vi.spyOn(backend(), "pageOpen");
    vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
      hits: [], diagnostics: [], explanation: { branches: [] }, cancelled: false,
    });
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
    input.value = "Brand new page";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => expect(root.textContent).toContain("Create page: Brand new page"));
    const create = [...root.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')]
      .find((row) => row.textContent?.includes("Create page:"))!;
    create.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
    await vi.waitFor(() => expect(resolve).toHaveBeenCalled());
    resetStore();
    resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });
    finish({ kind: "absent", id: "pages/Brand new page.md" });
    await Promise.resolve();
    await Promise.resolve();
    expect(save).not.toHaveBeenCalled();
    expect(open).not.toHaveBeenCalled();
    expect(currentRouter().route()).toEqual({ kind: "journals" });
    dispose();
    resolve.mockRestore();
    save.mockRestore();
    open.mockRestore();
  });

  it("does not create or navigate to a page after its named read finishes in another graph (I-20)", async () => {
    let finish!: (result: PageRead | null) => void;
    const read = vi.spyOn(backend(), "getPage").mockImplementationOnce(() =>
      new Promise((done) => { finish = done; })
    );
    await bindTestHost();
    const save = vi.spyOn(backend(), "pageSubmit");
    const open = vi.spyOn(backend(), "pageOpen");
    vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
      hits: [], diagnostics: [], explanation: { branches: [] }, cancelled: false,
    });
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
    input.value = "2026-02-11";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => expect(root.textContent).toContain("Create page: 2026-02-11"));
    const create = [...root.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')]
      .find((row) => row.textContent?.includes("Create page:"))!;
    create.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
    await vi.waitFor(() => expect(read).toHaveBeenCalled());
    resetStore();
    resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });
    finish(null);
    await Promise.resolve();
    await Promise.resolve();
    expect(save).not.toHaveBeenCalled();
    expect(open).not.toHaveBeenCalled();
    expect(currentRouter().route()).toEqual({ kind: "journals" });
    dispose();
    read.mockRestore();
    save.mockRestore();
    open.mockRestore();
  });

  it.each([
    [true, true],
    [false, false],
  ] as const)("renders the result-window affordance only when page results are truncated (%s)", async (truncated, expected) => {
    vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
      hits: [{
        entity: "page",
        page: { name: "Needle page", kind: "page", date_key: null, path: "pages/needle.md" },
        display_text: "Needle page",
        evidence: [{ clause_id: 1, field: "page_name", mode: "fuzzy", spans: [{ start: 0, end: 6 }] }],
        score: 100,
        match_class: "prefix",
      }],
      diagnostics: [],
      explanation: { branches: [] },
      cancelled: false,
      has_more: { pages: truncated, blocks: false },
    });
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
    input.value = "Needle";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));

    await vi.waitFor(() => expect(root.textContent).toContain("Needle page"));
    expect(root.querySelector('[data-search-truncated="pages"]') !== null).toBe(expected);

    dispose();
  });

  it("opens an empty-query pathful Recent result at its exact physical owner", async () => {
    const sharedName = "Twin";
    const canonicalPath = "pages/client-a/Twin.md";
    const exactPath = "pages/client-b/Twin.md";
    const canonical: PageRead = {
      name: sharedName,
      kind: "page",
      title: sharedName,
      id: canonicalPath,
      pre_block: null,
      blocks: [{ id: "canonical-twin", raw: "Canonical sibling unchanged", collapsed: false, children: [] }],
    };
    loadSingle(canonical);
    setRecentPages([{ name: sharedName, kind: "page", path: exactPath }]);

    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    try {
      await vi.waitFor(() => {
        const rows = [...root.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')];
        expect(rows).toHaveLength(1);
        expect(rows[0].textContent).toContain(sharedName);
      });

      root.querySelector<HTMLInputElement>(".switcher-input")!.dispatchEvent(new KeyboardEvent("keydown", {
        key: "Enter", bubbles: true, cancelable: true,
      }));

      expect(currentRouter().route()).toEqual({ kind: "page", name: sharedName, pageKind: "page", path: exactPath });
      expect(canonical.blocks[0].raw).toBe("Canonical sibling unchanged");
    } finally {
      dispose();
    }
  });

  // master c5279d186 (GH #490/#332): a rejected search read used to throw out of
  // the switcher's render; now it says the search could not load, never
  // "No matched results", and the switcher stays usable.
  it("says a failed search could not load instead of throwing or claiming no results", async () => {
    vi.spyOn(backend(), "runGraphSearch").mockRejectedValue(new Error("search backend unavailable"));
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
    input.value = "anything";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => expect(root.querySelector(".resource-failure")).not.toBeNull());
    expect(root.querySelector(".resource-failure")!.textContent).toContain("Couldn’t load search results.");
    expect(root.textContent).not.toContain("search backend unavailable");
    expect(root.textContent).not.toContain("No matched results");
    expect(root.querySelector(".switcher-input")).not.toBeNull();
    dispose();
  });

  it("shows alias context on an alias-matched page and navigates to the canonical owner (GH #353)", async () => {
    vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
      hits: [{
        entity: "page",
        page: { name: "Research Hub", kind: "page", date_key: null, path: "pages/research-hub.md" },
        display_text: "book",
        evidence: [{ clause_id: 1, field: "page_name", mode: "fuzzy", spans: [{ start: 0, end: 4 }] }],
        score: 100,
        match_class: "exact",
        matched_alias: "book",
      }],
      diagnostics: [],
      explanation: { branches: [] },
      cancelled: false,
      has_more: { pages: false, blocks: false },
    });
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    try {
      const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
      input.value = "book";
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));

      await vi.waitFor(() => {
        // Commands whose labels fuzzy-match the query may follow; the page
        // result is the one row outside them, and it comes first.
        const rows = [...root.querySelectorAll<HTMLElement>(".switcher-section")]
          .filter((section) => !section.querySelector(".switcher-group-header")?.textContent?.includes("Commands"))
          .flatMap((section) => [...section.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')]);
        expect(rows).toHaveLength(1);
        expect(rows[0].textContent).toContain("Research Hub");
        expect(root.querySelector('.switcher-row[role="option"]')).toBe(rows[0]);
        // The alias is display/match context, never the navigation target.
        expect(rows[0].querySelector(".switcher-alias")?.textContent).toContain("book");
        expect(rows[0].textContent).not.toContain("Create page:");
      });

      input.dispatchEvent(new KeyboardEvent("keydown", {
        key: "Enter", bubbles: true, cancelable: true,
      }));
      expect(currentRouter().route()).toEqual({ kind: "page", name: "Research Hub", pageKind: "page", path: "pages/research-hub.md" });
    } finally {
      dispose();
    }
  });

  it("opens a selected page in the right sidebar on Shift-only Enter", async () => {
    const search = vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
      hits: [{
        entity: "page",
        page: { name: "Sidebar target", kind: "page", date_key: null, path: "pages/sidebar-target.md" },
        display_text: "Sidebar target",
        evidence: [{ clause_id: 1, field: "page_name", mode: "fuzzy", spans: [{ start: 0, end: 7 }] }],
        score: 100,
        match_class: "exact",
      }],
      diagnostics: [],
      explanation: { branches: [] },
      cancelled: false,
    });
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
    input.value = "Sidebar target";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => {
      const rows = [...root.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')];
      expect(rows).toHaveLength(1);
      expect(rows[0].textContent).toContain("Sidebar target");
      expect(rows[0].textContent).not.toContain("Create page:");
    });

    input.dispatchEvent(new KeyboardEvent("keydown", {
      key: "Enter", shiftKey: true, bubbles: true, cancelable: true,
    }));

    expect({ sidebar: rightSidebar(), currentRoute: currentRouter().route(), text: root.textContent }).toMatchObject({
      sidebar: [{ kind: "page", name: "Sidebar target", pageKind: "page", path: "pages/sidebar-target.md" }],
      currentRoute: { kind: "journals" },
    });
    expect(root.querySelector(".switcher")).toBeNull();
    search.mockRestore();
    dispose();
  });

  it.each([
    ["Ctrl", { ctrlKey: true }],
    ["Command", { metaKey: true }],
  ] as const)("does not reinterpret %s-Shift-Enter as sidebar activation", async (_label, modifier) => {
    vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
      hits: [{
        entity: "page",
        page: { name: "Ordinary target", kind: "page", date_key: null, path: "pages/ordinary-target.md" },
        display_text: "Ordinary target",
        evidence: [{ clause_id: 1, field: "page_name", mode: "fuzzy", spans: [{ start: 0, end: 8 }] }],
        score: 100,
        match_class: "exact",
      }],
      diagnostics: [], explanation: { branches: [] }, cancelled: false,
    });
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
    input.value = "Ordinary target";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => {
      const rows = [...root.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')];
      expect(rows).toHaveLength(1);
      expect(rows[0].textContent).toContain("Ordinary target");
      expect(rows[0].textContent).not.toContain("Create page:");
    });

    input.dispatchEvent(new KeyboardEvent("keydown", {
      key: "Enter", shiftKey: true, ...modifier, bubbles: true, cancelable: true,
    }));

    expect(rightSidebar()).toEqual([]);
    expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Ordinary target", pageKind: "page" });
    dispose();
  });

  it("keeps Alt other-pane precedence when Shift is also held", async () => {
    vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
      hits: [{
        entity: "page",
        page: { name: "Other-pane target", kind: "page", date_key: null, path: "pages/other-pane-target.md" },
        display_text: "Other-pane target",
        evidence: [{ clause_id: 1, field: "page_name", mode: "fuzzy", spans: [{ start: 0, end: 5 }] }],
        score: 100,
        match_class: "exact",
      }],
      diagnostics: [], explanation: { branches: [] }, cancelled: false,
    });
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
    input.value = "Other-pane target";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => {
      const rows = [...root.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')];
      expect(rows).toHaveLength(1);
      expect(rows[0].textContent).toContain("Other-pane target");
      expect(rows[0].textContent).not.toContain("Create page:");
    });

    input.dispatchEvent(new KeyboardEvent("keydown", {
      key: "Enter", shiftKey: true, altKey: true, bubbles: true, cancelable: true,
    }));

    const targetPane = layoutPaneIds().find((id) => id !== "main");
    expect(rightSidebar()).toEqual([]);
    expect(currentRouter().route()).toMatchObject({ kind: "journals" });
    expect(targetPane).toBeDefined();
    expect(paneRouter(targetPane!).route()).toMatchObject({
      kind: "page", name: "Other-pane target", pageKind: "page",
    });
    dispose();
  });

  it("opens an unloaded selected block in the sidebar by its authored id without writing any file", async () => {
    const runtimeId = "runtime-unloaded-block";
    const authoredId = "7eab7af1-1b53-4baa-9082-c1d63540e123";
    const canonicalPath = "pages/unloaded.md";
    const exactPath = "pages/duplicates/unloaded.md";
    const canonical: PageRead = {
      name: "Unloaded", kind: "page", title: "Unloaded", pre_block: null,
      id: canonicalPath, rev: "canonical-rev",
      blocks: [{ id: "canonical-block", raw: "canonical sibling bytes", collapsed: false, children: [] }],
    };
    const exact: PageRead = {
      name: "Unloaded", kind: "page", title: "Unloaded", pre_block: null,
      id: exactPath, rev: "exact-rev",
      blocks: [{
        id: runtimeId,
        raw: `needle block\nid:: ${authoredId}`,
        collapsed: false,
        children: [],
        properties: [["ID", authoredId]],
      }],
    };
    const disk = new Map<string, string>([
      [canonicalPath, JSON.stringify(canonical)],
      [exactPath, JSON.stringify(exact)],
    ]);
    const canonicalBytes = disk.get(canonicalPath)!;
    const exactBytes = disk.get(exactPath)!;
    loadSingle(JSON.parse(canonicalBytes) as PageRead);

    const getPage = vi.spyOn(backend(), "getPage").mockResolvedValue(null);
    vi.spyOn(backend(), "getPageByPath").mockImplementation(async (path) => {
      const bytes = disk.get(path);
      return bytes ? JSON.parse(bytes) as PageRead : null;
    });
    await bindTestHost();
    const submits = vi.spyOn(backend(), "pageSubmit").mockImplementation(async (_session, _id, key, dto) => {
      disk.set(key, JSON.stringify({ ...dto, id: key }));
      return null;
    });
    const deletes = vi.spyOn(backend(), "pageDelete").mockResolvedValue("applied");
    vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
      hits: [{
        entity: "block",
        page: "Unloaded",
        kind: "page",
        path: exactPath,
        block: {
          id: runtimeId,
          raw: `needle block\nid:: ${authoredId}`,
          collapsed: false,
          children: [],
          breadcrumb: [],
          properties: [["ID", authoredId]],
        },
        display_text: "needle block",
        evidence: [{ clause_id: 1, field: "visible_content", mode: "contains", spans: [{ start: 0, end: 6 }] }],
        match_class: "body_evidence",
      }],
      diagnostics: [], explanation: { branches: [] }, cancelled: false,
    });
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
    input.value = "needle";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    const blockRow = await vi.waitFor(() => {
      const row = root.querySelector<HTMLElement>(".switcher-row.block-result");
      expect(row).not.toBeNull();
      return row!;
    });
    blockRow.dispatchEvent(new MouseEvent("mousemove", { bubbles: true }));
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", shiftKey: true, bubbles: true, cancelable: true }));

    await vi.waitFor(() => expect(rightSidebar()).toEqual([{
      kind: "block", uuid: authoredId, page: "Unloaded", pageKind: "page",
      path: exactPath,
    }]));
    // Browsing never mutates the graph: neither file is written, byte for byte.
    await Promise.resolve();
    expect(getPage).not.toHaveBeenCalled();
    expect(submits).not.toHaveBeenCalled();
    expect(deletes).not.toHaveBeenCalled();
    expect(disk.get(exactPath)).toBe(exactBytes);
    expect(disk.get(canonicalPath)).toBe(canonicalBytes);
    expect(canonical.blocks[0].raw).toBe("canonical sibling bytes");
    dispose();
    submits.mockRestore();
    deletes.mockRestore();
  });

  it("retains one noncanonical path through current alternate and background page/block activation", async () => {
    const path = "pages/duplicates/Twin.md";
    loadSingle({ id: "pages/Current.md", name: "Current", kind: "page", title: "Current", pre_block: null, blocks: [] });
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue({
      id: path, name: "Twin", kind: "page", title: "Twin", pre_block: null,
      blocks: [{ id: "exact-runtime-block", raw: "owned needle\nid:: exact-authored-block", collapsed: false, children: [] }],
    });
    vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
      hits: [
        {
          entity: "page",
          page: { name: "Twin", kind: "page", date_key: null, path },
          display_text: "Twin",
          evidence: [{ clause_id: 1, field: "page_name", mode: "fuzzy", spans: [{ start: 0, end: 4 }] }],
          score: 100,
          match_class: "exact",
        },
        {
          entity: "block",
          page: "Twin",
          kind: "page",
          path,
          block: {
            id: "exact-runtime-block",
            raw: "owned needle\nid:: exact-authored-block",
            collapsed: false,
            children: [],
            breadcrumb: [],
            properties: [["id", "exact-authored-block"]],
          },
          display_text: "owned needle",
          evidence: [{ clause_id: 2, field: "visible_content", mode: "contains", spans: [{ start: 6, end: 12 }] }],
          match_class: "body_evidence",
        },
      ],
      diagnostics: [], explanation: { branches: [] }, cancelled: false,
    });
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    const openResults = async () => {
      openSwitcher();
      const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
      input.value = "needle";
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      const rows = await vi.waitFor(() => {
        const found = [...root.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')];
        expect(found).toHaveLength(2);
        return found;
      });
      return { input, pageRow: rows[0], blockRow: rows[1] };
    };

    try {
      const first = await openResults();
      first.pageRow.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 1 }));
      expect(currentRouter().tabs().map(tabRoute)).toContainEqual({ kind: "page", name: "Twin", pageKind: "page", path });

      first.blockRow.dispatchEvent(new MouseEvent("mousemove", { bubbles: true }));
      first.input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
      await vi.waitFor(() => expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Twin", pageKind: "page", path }));

      const alternate = await openResults();
      alternate.blockRow.dispatchEvent(new MouseEvent("mousemove", { bubbles: true }));
      alternate.input.dispatchEvent(new KeyboardEvent("keydown", {
        key: "Enter", altKey: true, bubbles: true, cancelable: true,
      }));
      const targetPane = await vi.waitFor(() => {
        const pane = layoutPaneIds().find((id) => id !== "main");
        expect(pane).toBeDefined();
        return pane;
      });
      expect(targetPane).toBeDefined();
      expect(paneRouter(targetPane!).route()).toMatchObject({
        kind: "page", name: "Twin", pageKind: "page", path,
      });

      const background = await openResults();
      background.blockRow.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 1 }));
      await vi.waitFor(() => expect(currentRouter().tabs().map(tabRoute)).toContainEqual({
        kind: "page", name: "Twin", pageKind: "page", block: "exact-authored-block", path,
      }));
    } finally {
      dispose();
    }
  });

  it("requests a path-authoritative current-page block scope and hides global providers", async () => {
    resetPaneLayoutToSingle({
      tabs: [{ history: [{ kind: "page", name: "Main", pageKind: "page", path: "pages/Main.md" }], pos: 0, pinned: false }],
      activeIndex: 0,
    });
    const other = splitPane("main", "row")!;
    paneRouter(other).replaceActiveRoute({ kind: "page", name: "Twin", pageKind: "page", path: "pages/second/Twin.md" });
    focusPane(other);
    const search = vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
      hits: [{
        entity: "block",
        page: "Twin",
        kind: "page",
        block: { id: "block-1", raw: "owned needle", collapsed: true, children: [], breadcrumb: ["Collapsed parent"] },
        display_text: "owned needle",
        evidence: [{ clause_id: 1, field: "visible_content", mode: "contains", spans: [{ start: 6, end: 12 }] }],
        match_class: "body_evidence",
      }],
      diagnostics: [],
      explanation: { branches: [] },
      cancelled: false,
    });
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher({ mode: "current-page" });
    await Promise.resolve();
    focusPane("main"); // overlay pointer/focus changes must not retarget the scope
    const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
    input.value = "needle";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => expect(search).toHaveBeenCalled());

    expect(search).toHaveBeenLastCalledWith(
      "needle", 0, 100, "quick-switch:current-page:blocks", false,
      { name: "Twin", pageKind: "page", path: "pages/second/Twin.md" }, undefined, undefined, false,
    );
    await vi.waitFor(() => expect([...root.querySelectorAll(".switcher-group-header")].map((node) => node.textContent)).toEqual(["Current page1"]));
    expect(root.textContent).not.toContain("Create page:");
    expect(root.querySelector("[data-open-search-tab]")).toBeNull();
    search.mockRestore();
    dispose();
  });

  it("falls back to ordinary global search when current-page search opens from a non-page route", async () => {
    const search = vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
      hits: [], diagnostics: [], explanation: { branches: [] }, cancelled: false,
    });
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher({ mode: "current-page" });
    const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
    input.value = "global";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => expect(search.mock.calls.at(-1)?.[0]).toBe("global"));

    await vi.waitFor(() => expect(search).toHaveBeenCalledWith("global", 100, 0, "quick-switch:pages", false, undefined, undefined, undefined, false));
    await vi.waitFor(() => expect(search).toHaveBeenCalledWith("global", 0, 100, "quick-switch:blocks", false, undefined, undefined, undefined, false));
    expect(root.textContent).toContain("Create page: global");
    expect(root.querySelector("[data-open-search-tab]")).not.toBeNull();
    dispose();
  });

  it("suppresses Create when the backend classifies a canonical-equivalent page as exact", async () => {
    vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
      hits: [{
        entity: "page",
        page: { name: "Cafe\u0301", kind: "page", date_key: null, path: "pages/cafe.md" },
        display_text: "Cafe\u0301",
        evidence: [{ clause_id: 1, field: "page_name", mode: "fuzzy", spans: [{ start: 0, end: 5 }] }],
        score: 1500,
        match_class: "exact",
      }],
      diagnostics: [], explanation: { branches: [] }, cancelled: false,
    });
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
    input.value = "Café";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => expect(root.textContent).toContain("Cafe\u0301"));
    expect(root.textContent).not.toContain("Create page:");
    dispose();
  });

  it("refreshes canonical page inventory after a direct create", async () => {
    await bindTestHost();
    const save = vi.spyOn(backend(), "pageSubmit");
    const before = pageInventoryRev();
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    try {
      openSwitcher();
      const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
      input.value = "Fresh canonical page";
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      await vi.waitFor(() => {
        expect([...root.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')]
          .some((row) => row.textContent?.includes("Create page: Fresh canonical page"))).toBe(true);
      });
      const create = [...root.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')]
        .find((row) => row.textContent?.includes("Create page: Fresh canonical page"))!;
      create.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
      await vi.waitFor(() => expect(save).toHaveBeenCalledTimes(1));
      // Saved to the id the backend proposed for a new page (B15b).
      const [, , key, , , resolve, kinds] = save.mock.calls[0];
      expect([key, resolve, kinds]).toEqual(["pages/Fresh canonical page.md", null, ["create-page"]]);
      expect(submittedPages(save)[0].name).toBe("Fresh canonical page");
      await vi.waitFor(() => expect(pageInventoryRev()).toBeGreaterThan(before));
    } finally {
      save.mockRestore();
      dispose();
    }
  });

  it("reports a failed page create while keeping the draft route available", async () => {
    await bindTestHost();
    // The host took the create but its save failed terminally (e.g. disk full):
    // the publication wait answers false.
    const save = vi.spyOn(backend(), "pageWait").mockResolvedValue(false);
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    try {
      openSwitcher();
      const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
      input.value = "Failed create";
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      await vi.waitFor(() => expect([...root.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')]
        .some((row) => row.textContent?.includes("Create page: Failed create"))).toBe(true));
      const create = [...root.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')]
        .find((row) => row.textContent?.includes("Create page: Failed create"))!;
      create.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
      await vi.waitFor(() => expect(toasts().some((toast) => toast.kind === "error"
        && toast.message.includes("Could not create “Failed create”"))).toBe(true));
      expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Failed create" });
    } finally {
      save.mockRestore();
      dispose();
    }
  });

  it("Create on an existing page name opens that page and writes no file (open-or-create)", async () => {
    // The Create row shows before the search debounce, so a fast Enter can reach
    // it for a page that exists. Creating over it was refused and left an unsaved
    // phantom page whose every edit conflicted (og bench, 2026-09-27).
    await bindTestHost();
    const save = vi.spyOn(backend(), "pageSubmit");
    const existing: PageRead = {
      name: "Bench Hub", kind: "page", title: "Bench Hub", pre_block: null, id: "pages/Bench Hub.md",
      blocks: [{ id: "hub-root", raw: "hub body", collapsed: false, children: [] }],
    };
    const resolve = vi.spyOn(backend(), "resolvePage")
      .mockResolvedValue({ kind: "existing", id: existing.id, others: [] });
    const byPath = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(existing);
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    try {
      openSwitcher();
      const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
      input.value = "bench hub";
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      await vi.waitFor(() => {
        expect([...root.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')]
          .some((row) => row.textContent?.includes("Create page: bench hub"))).toBe(true);
      });
      const create = [...root.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')]
        .find((row) => row.textContent?.includes("Create page: bench hub"))!;
      create.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
      await vi.waitFor(() => expect(currentRouter().route()).toMatchObject({
        kind: "page", name: "Bench Hub", pageKind: "page", path: "pages/Bench Hub.md",
      }));
      expect(resolve).toHaveBeenCalledExactlyOnceWith("bench hub", "page");
      expect(byPath).toHaveBeenCalledExactlyOnceWith(existing.id);
      expect(save).not.toHaveBeenCalled();
      expect(toasts().some((toast) => toast.message.includes("Could not create “bench hub”"))).toBe(false);
    } finally {
      save.mockRestore();
      resolve.mockRestore();
      byPath.mockRestore();
      dispose();
    }
  });

  it("Create on an alias name opens the alias owner and writes no file (B15b, Martin 2026-09-26)", async () => {
    // The Create row shows before the 110 ms search debounce, so an alias name
    // can reach it. v0.6.5 created `Nickname.md`; now it opens the alias owner.
    await bindTestHost();
    const save = vi.spyOn(backend(), "pageSubmit");
    const owner: PageRead = {
      name: "Owner", kind: "page", title: "Owner", pre_block: "alias:: Nickname", id: "pages/Owner.md",
      blocks: [{ id: "owner-root", raw: "owner body", collapsed: false, children: [] }],
    };
    const resolve = vi.spyOn(backend(), "resolvePage")
      .mockResolvedValue({ kind: "alias", owners: [owner.id, "pages/Z owner.md"] });
    const byPath = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(owner);
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    try {
      openSwitcher();
      const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
      input.value = "Nickname";
      input.dispatchEvent(new InputEvent("input", { bubbles: true }));
      await vi.waitFor(() => {
        expect([...root.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')]
          .some((row) => row.textContent?.includes("Create page: Nickname"))).toBe(true);
      });
      const create = [...root.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')]
        .find((row) => row.textContent?.includes("Create page: Nickname"))!;
      create.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
      await vi.waitFor(() => expect(currentRouter().route()).toMatchObject({
        kind: "page", name: "Owner", pageKind: "page", path: "pages/Owner.md",
      }));
      expect(resolve).toHaveBeenCalledExactlyOnceWith("Nickname", "page");
      expect(byPath).toHaveBeenCalledExactlyOnceWith(owner.id);
      expect(save).not.toHaveBeenCalled();
    } finally {
      save.mockRestore();
      resolve.mockRestore();
      byPath.mockRestore();
      dispose();
    }
  });

  it("opens an empty virtual Search tab from an enabled authoring action", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    const graphSearch = vi.spyOn(backend(), "runGraphSearch");
    await new Promise((resolve) => setTimeout(resolve, 180));
    const openTab = root.querySelector("[data-open-search-tab]") as HTMLButtonElement;
    expect(openTab.disabled).toBe(false);
    expect(openTab.textContent).toContain("Open search tab");
    openTab.click();
    expect(currentRouter().route()).toMatchObject({ kind: "query", sourceKind: "search", source: "", presentation: "search" });
    expect(graphSearch).not.toHaveBeenCalled();
    graphSearch.mockRestore();
    await currentRouter().closeTab(currentRouter().activeId());
    dispose();
  });

  it("keeps a non-main origin despite overlay pointer retargeting and honors embryo/PDF ownership", async () => {
    resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name: "Main", pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
    const other = splitPane("main", "row")!;
    focusPane(other);
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher(); await Promise.resolve();
    // The global overlay's capture tracker reports this pointer as main before
    // the button click. The route must still use the snapshot above.
    focusPane("main");
    (root.querySelector("[data-open-search-tab]") as HTMLButtonElement).click();
    expect(paneRouter(other).route()).toMatchObject({ kind: "query", source: "" });

    focusPane("main");
    openSwitcher({ mode: "embryo", paneId: other, prefill: " embryo " }); await Promise.resolve();
    (root.querySelector("[data-open-search-tab]") as HTMLButtonElement).click();
    expect(paneRouter(other).route()).toMatchObject({ kind: "query", source: "embryo" });

    setFocusedPaneId("pdf");
    openSwitcher(); await Promise.resolve();
    (root.querySelector("[data-open-search-tab]") as HTMLButtonElement).click();
    expect(paneRouter("main").route()).toMatchObject({ kind: "query", source: "" });
    dispose();
  });

  it("keeps invalid sources promotable after their debounced diagnostic and exposes a stale-origin retry path", async () => {
    const root = document.createElement("div"); document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher(); await Promise.resolve();
    const input = root.querySelector<HTMLInputElement>(".switcher-input")!;
    input.value = "/(unclosed/"; input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await new Promise((resolve) => setTimeout(resolve, 180));
    expect((root.querySelector("[data-open-search-tab]") as HTMLButtonElement).disabled).toBe(false);
    closeSwitcher();

    const other = splitPane("main", "row")!;
    focusPane(other); openSwitcher(); await Promise.resolve();
    closePane(other);
    (root.querySelector("[data-open-search-tab]") as HTMLButtonElement).click();
    expect(currentRouter().route().kind).not.toBe("query");
    expect(toasts().at(-1)?.message).toContain("no longer available");
    expect(root.querySelector(".switcher")).not.toBeNull();
    dispose();
  });

  it("is keyboard-accessible and Escape returns focus to search before closing", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    await Promise.resolve();

    const button = root.querySelector(".switcher-syntax-toggle") as HTMLButtonElement;
    const input = root.querySelector(".switcher-input") as HTMLInputElement;
    expect(button.getAttribute("aria-expanded")).toBe("false");
    button.focus();
    button.click();
    expect(button.getAttribute("aria-expanded")).toBe("true");
    expect(root.querySelectorAll(".switcher-syntax-row")).toHaveLength(5);

    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    await Promise.resolve();
    expect(button.getAttribute("aria-expanded")).toBe("false");
    expect(document.activeElement).toBe(input);
    expect(root.querySelector(".switcher")).not.toBeNull();

    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    expect(root.querySelector(".switcher")).toBeNull();
    dispose();
  });

  it("separates block context from a bounded evidence excerpt and exposes combobox semantics", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    openSwitcher();
    await Promise.resolve();

    const input = root.querySelector(".switcher-input") as HTMLInputElement;
    input.value = "Tine";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await new Promise((resolve) => setTimeout(resolve, 180));
    await Promise.resolve();

    expect(input.getAttribute("role")).toBe("combobox");
    expect(input.getAttribute("aria-controls")).toBe("switcher-results");
    const block = root.querySelector('.switcher-row[role="option"] .search-result-excerpt');
    expect(block).not.toBeNull();
    expect(block?.parentElement?.querySelector(".search-result-context")).not.toBeNull();
    expect(block?.textContent?.length).toBeLessThanOrEqual(220);

    const openTab = root.querySelector("[data-open-search-tab]") as HTMLButtonElement;
    expect(openTab.disabled).toBe(false);
    openTab.click();
    expect(currentRouter().route()).toMatchObject({ kind: "query", source: "Tine", presentation: "search" });
    await currentRouter().closeTab(currentRouter().activeId());

    dispose();
  });
});

describe("QuickSwitcher page-result long-press (GH #207)", () => {
  it("opens a page result's context menu on a still touch hold and keeps Search open", async () => {
    const { contextMenu, closeContextMenu, switcherOpen } = await import("../ui");
    const { LONG_PRESS_DELAY } = await import("../render/longPress");
    setRecentPages([{ name: "Alpha", kind: "page", path: "pages/Alpha.md" }]);
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <QuickSwitcher />, root);
    try {
      openSwitcher();
      await vi.waitFor(() => expect(root.querySelector(".switcher-row")).not.toBeNull());
      const row = root.querySelector<HTMLElement>(".switcher-row")!;
      vi.useFakeTimers();
      row.dispatchEvent(new PointerEvent("pointerdown", {
        bubbles: true, cancelable: true, pointerType: "touch", isPrimary: true, pointerId: 7, clientX: 12, clientY: 24,
      }));
      vi.advanceTimersByTime(LONG_PRESS_DELAY);
      expect(contextMenu()).toMatchObject({ kind: "page", name: "Alpha" });
      expect(switcherOpen()).toBe(true);
    } finally {
      vi.useRealTimers();
      closeContextMenu();
      dispose();
    }
  });
});
