// Family 22 (master fdf2490fc, 7b162cb8d, c3adf171c, GH #211 favorites part):
// the Favorites list renders the arrangement tree, edits groups in place and
// reorders/nests rows by pointer drag, persisting through the real store.
import type { FavoritesChange } from "../interface/ipc.gen";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { render } from "solid-js/web";
import "../graph"; // installs the Favorites page door, as at app start
import { backend } from "../interface/backend";
import type { EditKinds } from "../editKind";
import type { PageDto } from "../types";
import { bindTestHost } from "../document/host/wiring.test.support";
import { contextMenu, favorites, seedFavorites, setContextMenu, setRecentPages, toggleFavorite } from "../ui";
import { favoritesLayout, favoritesPublished } from "../favorites";
import { layoutToMarkdown } from "../favoritesLayout";
import { applyChangeSummary } from "../changeSummary";
import { flushChangeKeys } from "../changeKeys";
import { setToasts, toasts } from "../toasts";
import type { BlockDto } from "../types";
import { current } from "../navigation";
import { paneRouter, resetPaneLayoutToSingle } from "../navigation/panes";
import { setNavReuseTabs } from "../prefs/navSettings";
import { Sidebar } from "../shell/Sidebar";
import { ContextMenu } from "../actions/ContextMenu";

const settle = async () => { for (let i = 0; i < 30; i++) await Promise.resolve(); await new Promise((r) => setTimeout(r, 0)); };
function setRect(el: Element, top: number) {
  Object.defineProperty(el, "getBoundingClientRect", { configurable: true,
    value: () => ({ x: 0, y: top, left: 0, top, width: 200, height: 30, right: 200, bottom: top + 30, toJSON: () => ({}) }) });
}
const pointer = (type: string, x: number, y: number) =>
  new ((window as { PointerEvent?: typeof PointerEvent }).PointerEvent ?? MouseEvent)(type,
    { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 0, buttons: 1 }) as PointerEvent;

const touch = (type: string, x: number, y: number) => {
  const event = pointer(type, x, y);
  Object.defineProperty(event, "pointerType", { value: "touch" });
  return event;
};

/** What the page host was handed: each submitted page and its edit kinds. */
let saved: { page: PageDto; kinds: EditKinds }[];
let configWrites: FavoritesChange[];
beforeEach(async () => {
  await bindTestHost();
  saved = [];
  configWrites = [];
  // The store holds what the page host took (it publishes every take), at the
  // revision the host answers an Open with.
  vi.spyOn(backend(), "getPage").mockImplementation(async (name: string) => {
    const page = saved.findLast((s) => s.page.name === name)?.page;
    return page ? { ...page, id: `pages/${name}.md`, rev: page.rev ?? "mock-rev" } : null;
  });
  vi.spyOn(backend(), "resolvePage").mockImplementation(async (name: string) => ({ kind: "absent", id: `pages/${name}.md` }));
  const submit = backend().pageSubmit.bind(backend());
  vi.spyOn(backend(), "pageSubmit").mockImplementation(async (...args) => {
    saved.push({ page: args[3], kinds: args[6] });
    return submit(...args);
  });
  vi.spyOn(backend(), "changeFavorites").mockImplementation(async (change) => {
    configWrites.push(change);
    return favorites().map((f) => f.name);
  });
});
afterEach(async () => {
  await settle();
  seedFavorites([]);
  setRecentPages([]);
  document.body.innerHTML = "";
  current().openRoute({ kind: "journals" });
  vi.restoreAllMocks();
});

function mount(names = ["Alpha", "Beta", "Gamma"], onActiveNavigationComplete?: () => void) {
  seedFavorites(names);
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(() => <Sidebar onActiveNavigationComplete={onActiveNavigationComplete} />, root);
  const rows = () => [...root.querySelectorAll<HTMLElement>("#sidebar-favorites-list .nav-page")];
  const layoutRows = () => rows().forEach((row, i) => setRect(row, i * 30));
  return { root, dispose, rows, layoutRows };
}
function drag(from: HTMLElement, to: HTMLElement, start: [number, number], end: [number, number]) {
  from.dispatchEvent(pointer("pointerdown", ...start));
  const prev = document.elementFromPoint;
  document.elementFromPoint = () => to;
  try {
    document.dispatchEvent(pointer("pointermove", ...end));
    document.dispatchEvent(pointer("pointerup", ...end));
  } finally { document.elementFromPoint = prev; }
}

describe("favorites arrangement in the sidebar", () => {
  it("GH #570: a Favorites page block row displays content and opens its source block", async () => {
    const uuid = "57000000-0000-4000-8000-000000000001";
    vi.spyOn(backend(), "getPage").mockResolvedValue({
      name: "Favorites", kind: "page", title: "Favorites", id: "pages/Favorites.md", rev: "1", format: "md",
      pre_block: "tine/favorites:: true", blocks: [{ id: "row", raw: `((${uuid}))`, children: [], collapsed: false }],
    } as never);
    vi.spyOn(backend(), "resolveBlocks").mockResolvedValue([{ page: "Source", kind: "page", blocks: [{ id: uuid, raw: "Important block", children: [], collapsed: false }] }] as never);
    const complete = vi.fn();
    const { root, dispose } = mount([], complete);
    seedFavorites([], "Favorites");
    try {
      await vi.waitFor(() => expect(root.querySelector("#sidebar-favorites-list")?.textContent).toContain("Important block"));
      root.querySelector<HTMLElement>("#sidebar-favorites-list .nav-page")!.click();
      expect(current().route()).toMatchObject({ kind: "page", name: "Source", block: uuid });
      expect(complete).toHaveBeenCalledOnce();
      expect(JSON.stringify(configWrites)).not.toContain(uuid);
    } finally { dispose(); }
  });

  describe("block favorite here-zoom", () => {
    const uuid = "57000000-0000-4000-8000-000000000042";

    async function mountBlockFavorite(sourcePage: string, sourcePath: string) {
      vi.spyOn(backend(), "getPage").mockImplementation(async (name: string) => {
        if (name === "Favorites") {
          return {
            name: "Favorites", kind: "page", title: "Favorites", id: "pages/Favorites.md", rev: "1", format: "md",
            pre_block: "tine/favorites:: true", blocks: [{ id: "fav-row", raw: `((${uuid}))`, children: [], collapsed: false }],
          };
        }
        return null;
      });
      vi.spyOn(backend(), "resolveBlocks").mockResolvedValue([{
        page: sourcePage, kind: "page", path: sourcePath,
        blocks: [{ id: uuid, raw: "Favorite target block", children: [], collapsed: false }],
      }]);
      const root = document.createElement("div");
      document.body.appendChild(root);
      const dispose = render(() => <Sidebar />, root);
      seedFavorites([], "Favorites");
      await vi.waitFor(() => expect(root.querySelector("#sidebar-favorites-list")?.textContent).toContain("Favorite target block"));
      const row = root.querySelector<HTMLElement>("#sidebar-favorites-list .nav-page")!;
      return { root, dispose, row };
    }

    it("pushes the block zoom onto Back history when already on the source page", async () => {
      setNavReuseTabs(true);
      resetPaneLayoutToSingle({
        tabs: [{
          history: [
            { kind: "journals" },
            { kind: "page", name: "Alpha", pageKind: "page", path: "pages/Alpha.md" },
          ],
          pos: 1,
          pinned: false,
        }],
        activeIndex: 0,
      });
      const { dispose, row } = await mountBlockFavorite("Alpha", "pages/Alpha.md");
      try {
        row.click();
        await settle();
        const tabs = paneRouter("main").tabs();
        expect(tabs).toHaveLength(1);
        expect(tabs[0].pos).toBe(2);
        expect(tabs[0].history).toEqual([
          { kind: "journals" },
          { kind: "page", name: "Alpha", pageKind: "page", path: "pages/Alpha.md" },
          { kind: "page", name: "Alpha", pageKind: "page", path: "pages/Alpha.md", block: uuid },
        ]);
      } finally {
        dispose();
      }
    });

    it("zooms in the active tab without overwriting another tab holding the whole source page under navReuseTabs", async () => {
      setNavReuseTabs(true);
      resetPaneLayoutToSingle({
        tabs: [
          { history: [{ kind: "page", name: "Other", pageKind: "page" }], pos: 0, pinned: false },
          { history: [{ kind: "page", name: "Alpha", pageKind: "page", path: "pages/Alpha.md" }], pos: 0, pinned: false },
        ],
        activeIndex: 0,
      });
      const { dispose, row } = await mountBlockFavorite("Alpha", "pages/Alpha.md");
      try {
        row.click();
        await settle();
        const tabs = paneRouter("main").tabs();
        expect(tabs).toHaveLength(2);
        expect(paneRouter("main").activeId()).toBe(tabs[0].id);
        expect(tabs[0].pos).toBe(1);
        expect(tabs[0].history[1]).toEqual({ kind: "page", name: "Alpha", pageKind: "page", path: "pages/Alpha.md", block: uuid });
        expect(tabs[1].history).toEqual([{ kind: "page", name: "Alpha", pageKind: "page", path: "pages/Alpha.md" }]);
      } finally {
        dispose();
      }
    });
  });
  it("reorders by a vertical drag and persists membership only, for a flat list", async () => {
    const { dispose, rows, layoutRows } = mount();
    layoutRows();
    const [alpha, , gamma] = rows();
    drag(alpha, gamma, [10, 10], [10, 85]);
    await settle();
    expect(favorites().map((f) => f.name)).toEqual(["Beta", "Gamma", "Alpha"]);
    expect(configWrites).toEqual([{ kind: "move", name: "Alpha", before: null }]);
    expect(saved).toEqual([]);
    dispose();
  });

  it.each(["ltr", "rtl"])("%s: nests toward inline-end of the grab point", async dir => {
    document.documentElement.dir = dir;
    const { dispose, rows, layoutRows } = mount();
    layoutRows();
    const [alpha, beta] = rows();
    drag(beta, alpha, [30, 40], [dir === "rtl" ? 10 : 50, 20]);
    await settle();
    expect(rows().map((row) => row.style.paddingInlineStart)).toEqual(["6px", "22px", "6px"]);
    expect(favorites().map((f) => f.name)).toEqual(["Alpha", "Beta", "Gamma"]);
    expect(saved[0].page.blocks.map((b) => [b.raw, b.children.map((c) => c.raw)])).toEqual([["[[Alpha]]", ["[[Beta]]"]], ["[[Gamma]]", []]]);
    expect(saved[0].kinds).toEqual(["create-page"]);
    expect(configWrites.at(-1)).toEqual({ kind: "start_page", page: "Favorites" });
    dispose();
    document.documentElement.removeAttribute("dir");
  });

  it("adds, renames, collapses and deletes a group without unfavoriting anything", async () => {
    const { root, dispose, rows, layoutRows } = mount(["Alpha", "Beta"]);
    root.querySelector<HTMLButtonElement>(".nav-fav-add-group")!.click();
    await settle();
    layoutRows();
    const group = rows()[2];
    expect(group.querySelector<HTMLInputElement>(".nav-fav-group-name")!.value).toBe("New group");
    drag(rows()[0], group, [10, 10], [30, 80]); // Alpha into the group
    await settle();
    expect(rows().map((r) => r.style.paddingInlineStart)).toEqual(["6px", "6px", "22px"]);
    const input = root.querySelector<HTMLInputElement>(".nav-fav-group-name")!;
    input.value = "Work";
    input.dispatchEvent(new Event("change", { bubbles: true }));
    await settle();
    expect(saved.at(-1)!.page.blocks.map((b) => b.raw)).toEqual(["[[Beta]]", "Work"]);
    root.querySelector<HTMLButtonElement>(".nav-fav-group-toggle")!.click();
    await settle();
    expect(rows()).toHaveLength(2);
    expect(favorites().map((f) => f.name)).toEqual(["Beta", "Alpha"]);
    root.querySelector<HTMLButtonElement>(".nav-fav-group-delete")!.click();
    await settle();
    expect(rows().map((r) => r.textContent)).toEqual([expect.stringContaining("Beta"), expect.stringContaining("Alpha")]);
    expect(favorites().map((f) => f.name)).toEqual(["Beta", "Alpha"]);
    dispose();
  });

  // A group is a row like any other, so it drags with everything it holds. Its
  // rename input is sized to its text (master c3adf171c) so there is somewhere
  // left to grab; the input itself deliberately never starts a drag.
  it("drags a whole group, carrying what it holds, by a part of the row that is not the input", async () => {
    const { root, dispose, rows, layoutRows } = mount(["Alpha", "Beta"]);
    root.querySelector<HTMLButtonElement>(".nav-fav-add-group")!.click();
    await settle();
    layoutRows();
    drag(rows()[0], rows()[2], [10, 10], [30, 80]); // Alpha into the group
    await settle();
    layoutRows();
    const [beta, group] = rows();
    expect(group.classList.contains("nav-fav-group")).toBe(true);
    const input = group.querySelector<HTMLInputElement>(".nav-fav-group-name")!;
    // Structural: an input stretched across the row leaves nothing to grab.
    expect(input.size).toBeGreaterThanOrEqual(4);
    drag(group, beta, [150, 40], [150, 5]); // pressed on the row, right of the input
    await settle();
    expect(saved.at(-1)!.page.blocks.map((b) => [b.raw, b.children.map((c) => c.raw)]))
      .toEqual([["New group", ["[[Alpha]]"]], ["[[Beta]]", []]]);
    expect(rows()).toHaveLength(3);
    dispose();
  });

  it("the group's rename input is not stretched across the row (CSS guard; jsdom has no layout)", () => {
    const css = readFileSync("src/styles/favorites.css", "utf8");
    const rule = /\.nav-fav-group-name\s*\{([^}]*)\}/.exec(css)![1].replace(/\/\*[\s\S]*?\*\//g, "");
    expect(rule).toMatch(/flex:\s*0\s+1\s+auto/);
    expect(rule).not.toMatch(/flex:\s*1\b/);
  });

  it("a press without movement navigates; the click ending a drag does not", async () => {
    const { dispose, rows, layoutRows } = mount();
    layoutRows();
    rows()[1].dispatchEvent(pointer("pointerdown", 10, 40));
    document.dispatchEvent(pointer("pointerup", 11, 41));
    rows()[1].click();
    await settle();
    expect(current().route()).toMatchObject({ kind: "page", name: "Beta" });
    current().openRoute({ kind: "journals" });
    drag(rows()[0], rows()[2], [10, 10], [10, 85]);
    rows()[2].click();
    await settle();
    expect(current().route().kind).toBe("journals");
    dispose();
  });

  it("suppresses text selection only while a drag runs", () => {
    const { dispose, rows, layoutRows } = mount();
    layoutRows();
    rows()[0].dispatchEvent(pointer("pointerdown", 10, 10));
    const prev = document.elementFromPoint;
    document.elementFromPoint = () => rows()[2];
    try {
      document.dispatchEvent(pointer("pointermove", 10, 70));
      expect(document.documentElement.classList.contains("drag-selection-suppressed")).toBe(true);
      document.dispatchEvent(pointer("pointercancel", 10, 70));
    } finally { document.elementFromPoint = prev; }
    expect(document.documentElement.classList.contains("drag-selection-suppressed")).toBe(false);
    dispose();
  });

  // D-20261019-FT1: the sidebar Tabs list's touch gesture (GH #704) on Favorites:
  // hold still to pick a row up, drag to reorder; a move before the hold scrolls.
  describe("touch hold (D-20261019-FT1)", () => {
    afterEach(() => { vi.useRealTimers(); setContextMenu(null); });
    /** Hold `from` for the hold delay, then drag to `to` and release. */
    function holdDrag(from: HTMLElement, to: HTMLElement, start: [number, number], end: [number, number], endTimers = true) {
      from.dispatchEvent(touch("pointerdown", ...start));
      vi.advanceTimersByTime(600);
      const prev = document.elementFromPoint;
      document.elementFromPoint = () => to;
      try {
        document.dispatchEvent(touch("pointermove", ...end));
        document.dispatchEvent(touch("pointerup", ...end));
      } finally { document.elementFromPoint = prev; }
      if (endTimers) vi.advanceTimersByTime(10); // false: keep the click that ends the drag inside its suppression window
    }

    it("a finger that moves at once scrolls: nothing is reordered or persisted", async () => {
      vi.useFakeTimers();
      const { dispose, rows, layoutRows } = mount();
      layoutRows();
      const [alpha, , gamma] = rows();
      alpha.dispatchEvent(touch("pointerdown", 10, 10));
      const prev = document.elementFromPoint;
      document.elementFromPoint = () => gamma;
      try {
        document.dispatchEvent(touch("pointermove", 10, 40));
        document.dispatchEvent(touch("pointermove", 10, 85));
        document.dispatchEvent(touch("pointerup", 10, 85));
      } finally { document.elementFromPoint = prev; }
      vi.advanceTimersByTime(1000); // a hold that was never cancelled would pick the row up now
      expect(favorites().map((f) => f.name)).toEqual(["Alpha", "Beta", "Gamma"]);
      expect(configWrites).toEqual([]);
      expect(document.documentElement.classList.contains("drag-selection-suppressed")).toBe(false);
      dispose();
    });

    it("a still hold then a drag reorders and persists exactly as the mouse drag does", async () => {
      vi.useFakeTimers();
      const { dispose, rows, layoutRows } = mount();
      layoutRows();
      const [alpha, , gamma] = rows();
      holdDrag(alpha, gamma, [10, 10], [10, 85]);
      vi.useRealTimers();
      await settle();
      expect(favorites().map((f) => f.name)).toEqual(["Beta", "Gamma", "Alpha"]);
      expect(configWrites).toEqual([{ kind: "move", name: "Alpha", before: null }]);
      expect(saved).toEqual([]);
      dispose();
    });

    it("a held row nests right of the grab point like the mouse drag", async () => {
      vi.useFakeTimers();
      const { dispose, rows, layoutRows } = mount();
      layoutRows();
      const [alpha, beta] = rows();
      holdDrag(beta, alpha, [10, 40], [30, 20]);
      vi.useRealTimers();
      await settle();
      expect(rows().map((row) => row.style.paddingInlineStart)).toEqual(["6px", "22px", "6px"]);
      expect(saved[0].page.blocks.map((b) => [b.raw, b.children.map((c) => c.raw)])).toEqual([["[[Alpha]]", ["[[Beta]]"]], ["[[Gamma]]", []]]);
      expect(configWrites.at(-1)).toEqual({ kind: "start_page", page: "Favorites" });
      dispose();
    });

    it("a held group row drags too, with what it holds", async () => {
      const { root, dispose, rows, layoutRows } = mount(["Alpha", "Beta"]);
      root.querySelector<HTMLButtonElement>(".nav-fav-add-group")!.click();
      await settle();
      layoutRows();
      drag(rows()[0], rows()[2], [10, 10], [30, 80]); // Alpha into the group, by mouse
      await settle();
      layoutRows();
      const [beta, group] = rows();
      vi.useFakeTimers();
      holdDrag(group, beta, [150, 40], [150, 5]);
      vi.useRealTimers();
      await settle();
      expect(saved.at(-1)!.page.blocks.map((b) => [b.raw, b.children.map((c) => c.raw)]))
        .toEqual([["New group", ["[[Alpha]]"]], ["[[Beta]]", []]]);
      dispose();
    });

    it("a tap still opens the favorite, and the click ending a held drag does not", async () => {
      vi.useFakeTimers();
      const { dispose, rows, layoutRows } = mount();
      layoutRows();
      rows()[1].dispatchEvent(touch("pointerdown", 10, 40));
      document.dispatchEvent(touch("pointerup", 10, 40));
      vi.advanceTimersByTime(10);
      rows()[1].click();
      await vi.advanceTimersByTimeAsync(0);
      expect(current().route()).toMatchObject({ kind: "page", name: "Beta" });
      current().openRoute({ kind: "journals" });
      holdDrag(rows()[0], rows()[2], [10, 10], [10, 85], false);
      rows()[2].click(); // the click a browser fires on the pointer-up of the drag
      await vi.advanceTimersByTimeAsync(0);
      expect(current().route().kind).toBe("journals");
      vi.advanceTimersByTime(10); // the drag's own cleanup timers must not outlive the case
      dispose();
    });

    // GH #921: a still hold opens the row's own menu (as a right-click does);
    // the platform's menu never opens; moving the held finger drags instead.
    it("GH #921: a still hold opens the row's menu, not the platform's; the release keeps it open", async () => {
      vi.useFakeTimers();
      const { dispose, rows, layoutRows } = mount();
      const menuRoot = document.body.appendChild(document.createElement("div"));
      const disposeMenu = render(() => <ContextMenu />, menuRoot);
      layoutRows();
      const beta = rows()[1];
      beta.dispatchEvent(touch("pointerdown", 10, 40));
      vi.advanceTimersByTime(600);
      expect(contextMenu()).toMatchObject({ kind: "page", name: "Beta", x: 10, y: 40 });
      const opened = contextMenu();
      // Android's own hold menu, arriving over the open menu, neither opens nor closes anything.
      const platform = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 10, clientY: 40 });
      document.querySelector(".ctx-overlay")!.dispatchEvent(platform);
      expect(platform.defaultPrevented).toBe(true);
      expect(contextMenu()).toBe(opened);
      document.dispatchEvent(touch("pointerup", 10, 40));
      // The release's compatibility click lands on the menu that opened under the finger.
      document.querySelector(".ctx-overlay")!.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, detail: 1 }));
      vi.advanceTimersByTime(10);
      expect(contextMenu()).toBe(opened);
      expect(current().route().kind).toBe("journals");
      expect(favorites().map((f) => f.name)).toEqual(["Alpha", "Beta", "Gamma"]);
      // The next tap is the user's: it closes the menu as ever.
      document.querySelector(".ctx-overlay")!.dispatchEvent(touch("pointerdown", 150, 150));
      document.querySelector<HTMLElement>(".ctx-overlay")!.click();
      expect(contextMenu()).toBeFalsy();
      vi.useRealTimers();
      // A mouse right-click still opens it.
      beta.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 10, clientY: 40 }));
      expect(contextMenu()).toMatchObject({ kind: "page", name: "Beta" });
      disposeMenu();
      dispose();
    });

    it.each(["touch", "pen"])("GH #921: Escape after a released %s hold lets another row open its keyboard context menu", (pointerType) => {
      vi.useFakeTimers();
      const { dispose, rows } = mount();
      const menuRoot = document.body.appendChild(document.createElement("div"));
      const disposeMenu = render(() => <ContextMenu />, menuRoot);
      const heldPointer = (type: string) => {
        const event = pointer(type, 10, 40);
        Object.defineProperty(event, "pointerType", { value: pointerType });
        return event;
      };
      try {
        rows()[1].dispatchEvent(heldPointer("pointerdown"));
        vi.advanceTimersByTime(600);
        expect(contextMenu()).toMatchObject({ kind: "page", name: "Beta" });
        document.dispatchEvent(heldPointer("pointerup")); // no compatibility click
        document.querySelector('[role="menu"]')!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
        expect(contextMenu()).toBeFalsy();
        rows()[0].dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, detail: 0 }));
        expect(contextMenu()).toMatchObject({ kind: "page", name: "Alpha" });
      } finally {
        document.dispatchEvent(heldPointer("pointerdown")); // retire ownership even on failure
        vi.advanceTimersByTime(10);
        disposeMenu();
        dispose();
      }
    });

    it("GH #921: moving the held finger closes the hold's menu and drags; a move before the hold opens none", async () => {
      vi.useFakeTimers();
      const { dispose, rows, layoutRows } = mount();
      layoutRows();
      const [alpha, , gamma] = rows();
      alpha.dispatchEvent(touch("pointerdown", 10, 10));
      document.dispatchEvent(touch("pointermove", 10, 40)); // before the hold: a scroll
      vi.advanceTimersByTime(1000);
      document.dispatchEvent(touch("pointerup", 10, 40));
      expect(contextMenu()).toBeFalsy();
      alpha.dispatchEvent(touch("pointerdown", 10, 10));
      vi.advanceTimersByTime(600);
      expect(contextMenu()).toMatchObject({ kind: "page", name: "Alpha" });
      const prev = document.elementFromPoint;
      document.elementFromPoint = () => gamma;
      try {
        document.dispatchEvent(touch("pointermove", 13, 14)); // a still finger's jitter keeps the menu
        expect(contextMenu()).toMatchObject({ kind: "page", name: "Alpha" });
        document.dispatchEvent(touch("pointermove", 10, 85));
        expect(contextMenu()).toBeFalsy();
        document.dispatchEvent(touch("pointerup", 10, 85));
      } finally { document.elementFromPoint = prev; }
      vi.advanceTimersByTime(10);
      vi.useRealTimers();
      await settle();
      expect(contextMenu()).toBeFalsy();
      expect(favorites().map((f) => f.name)).toEqual(["Beta", "Gamma", "Alpha"]);
      expect(configWrites).toEqual([{ kind: "move", name: "Alpha", before: null }]);
      dispose();
    });

    it("a mouse press never waits for a hold: a small move starts the drag at once", async () => {
      vi.useFakeTimers();
      const { dispose, rows, layoutRows } = mount();
      layoutRows();
      const [alpha, , gamma] = rows();
      drag(alpha, gamma, [10, 10], [10, 85]); // no timer advanced
      vi.useRealTimers();
      await settle();
      expect(favorites().map((f) => f.name)).toEqual(["Beta", "Gamma", "Alpha"]);
      dispose();
    });

    it("a finger on a group's rename input neither holds nor drags", async () => {
      const { root, dispose, rows, layoutRows } = mount(["Alpha", "Beta"]);
      root.querySelector<HTMLButtonElement>(".nav-fav-add-group")!.click();
      await settle();
      layoutRows();
      const group = rows()[2];
      const before = saved.length;
      vi.useFakeTimers();
      group.querySelector(".nav-fav-group-name")!.dispatchEvent(touch("pointerdown", 20, 70));
      vi.advanceTimersByTime(600);
      expect(document.documentElement.classList.contains("drag-selection-suppressed")).toBe(false);
      document.dispatchEvent(touch("pointerup", 20, 70));
      vi.useRealTimers();
      await settle();
      expect(saved.length).toBe(before);
      dispose();
    });
  });
});

describe("a row stays the same row", () => {
  const b = (raw: string, children: BlockDto[] = [], collapsed = false): BlockDto => ({ id: raw, raw, collapsed, children });
  const text = () => layoutToMarkdown(favoritesLayout());
  let page: BlockDto[] | null;
  let rev = 200_000;
  /** Another program writes the Favorites page. */
  const outside = async (blocks: BlockDto[]) => {
    page = blocks;
    applyChangeSummary({ rev: String(++rev), full: false, pages: ["favorites"], blocks: [], linksTo: [], props: {}, inventoryChanged: false });
    flushChangeKeys(true);
    await settle();
  };
  const onPage = async (blocks: BlockDto[]) => {
    page = blocks;
    vi.mocked(backend().getPage).mockImplementation(async (name: string) => page && name === "Favorites"
      ? { name, kind: "page", title: name, id: "pages/Favorites.md", rev: `r${rev}`, format: "md", pre_block: "tine.favorites:: true", blocks: page } as never : null);
    const view = mount([]);
    seedFavorites(["A"], "Favorites");
    await settle();
    return view;
  };
  const field = (at = 0) => document.querySelectorAll<HTMLInputElement>(".nav-fav-group-name")[at];
  /** Type into a group's name, up to the caret, without leaving the field. */
  const type = (input: HTMLInputElement, value: string, caret: number) => {
    input.focus();
    input.value = value;
    input.setSelectionRange(caret, caret);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  };
  const expectTyping = (value: string, caret: number) => {
    const active = document.activeElement as HTMLInputElement;
    expect([active.className, active.value, active.selectionStart, active.selectionEnd]).toEqual(["nav-fav-group-name", value, caret, caret]);
  };
  const leave = async (input: HTMLInputElement) => { input.dispatchEvent(new Event("change", { bubbles: true })); input.blur(); await settle(); };
  afterEach(() => setToasts([]));

  it.each(["nothing else", "a star", "a favorite added outside, noticed before the reply"])(
    "a new group's name being typed outlives the reply of its first save, with %s meanwhile", async (meanwhile) => {
      const { root, dispose } = mount(["Alpha"]);
      let reply!: () => void;
      vi.mocked(backend().changeFavorites).mockImplementationOnce(() => new Promise((done) => {
        reply = () => done(meanwhile.startsWith("a favorite") ? ["Outside", "Alpha"] : ["Alpha"]);
      }));
      root.querySelector<HTMLButtonElement>(".nav-fav-add-group")!.click();
      await settle();
      type(field(), "Proj", 2);
      if (meanwhile === "a star") toggleFavorite("Beta");
      if (meanwhile.startsWith("a favorite")) favoritesPublished(["Outside", "Alpha"], null);
      await settle();
      expectTyping("Proj", 2);
      reply();
      await settle();
      expectTyping("Proj", 2);
      expect(toasts()).toEqual([]);
      await leave(field());
      expect(text()).toContain("- Proj\n");
      if (meanwhile.startsWith("a favorite")) expect(text()).toContain("- [[Outside]]\n");
      dispose();
    });

  it("a newer group's name being typed outlives the echo of the write before it", async () => {
    const { root, dispose } = await onPage([b("[[A]]")]);
    const submit = vi.mocked(backend().pageSubmit).getMockImplementation()!;
    let release!: () => void;
    vi.mocked(backend().pageSubmit).mockImplementationOnce(async (...args) => {
      await new Promise<void>((done) => { release = done; });
      return submit(...args);
    });
    const add = root.querySelector<HTMLButtonElement>(".nav-fav-add-group")!;
    add.click();
    add.click();
    await settle();
    type(field(1), "Proj", 4);
    await outside([b("[[A]]"), b("New group")]);
    expectTyping("Proj", 4);
    release();
    await settle();
    expectTyping("Proj", 4);
    dispose();
  });

  it.each<[string, BlockDto[]]>([
    ["adds a favorite before it", [b("[[New]]"), b("[[A]]"), b("Work", [b("[[B]]")]), b("[[C]]")]],
    ["puts it last", [b("[[C]]"), b("[[A]]"), b("Work", [b("[[B]]")])]],
    ["puts it first", [b("Work", [b("[[B]]")]), b("[[C]]"), b("[[A]]")]],
    ["moves it into a new group", [b("[[A]]"), b("Home", [b("Work", [b("[[B]]")])]), b("[[C]]")]],
    ["moves it into a closed group", [b("[[A]]"), b("Home", [b("Work", [b("[[B]]")])], true), b("[[C]]")]],
    ["puts it last and drops another group", [b("[[C]]"), b("[[A]]"), b("Work", [b("[[B]]")])]],
    ["empties it", [b("[[A]]"), b("Work"), b("[[C]]")]],
    ["renames it", [b("[[A]]"), b("Office", [b("[[B]]")]), b("[[C]]")]],
  ])("typing a group's name goes on when another program %s", async (_what, blocks) => {
    const { dispose } = await onPage([b("[[A]]"), b("Work", [b("[[B]]")]), b("[[C]]"), b("Other")]);
    type(field(), "Proj", 1);
    await outside(blocks);
    expectTyping("Proj", 1);
    expect(toasts()).toEqual([]);
    await leave(document.activeElement as HTMLInputElement);
    expect(text()).toContain("- Proj\n");
    expect(text()).not.toMatch(/Work|Office/);
    dispose();
  });

  it("typing goes on in the right one of two groups with the same name", async () => {
    const { dispose } = await onPage([b("Work", [b("[[A]]")]), b("Work", [b("[[B]]")])]);
    type(field(1), "Proj", 4);
    await outside([b("Work", [b("[[B]]")]), b("[[A]]")]);
    expectTyping("Proj", 4);
    await leave(field());
    expect(text()).toBe("- Proj\n\t- [[B]]\n- [[A]]\n");
    dispose();
  });

  it("says so when the group whose name is being typed is gone", async () => {
    const { dispose } = await onPage([b("[[A]]"), b("Work", [b("[[B]]")])]);
    type(field(), "Proj", 4);
    await outside([b("[[A]]"), b("[[B]]")]);
    expect(toasts().map((toast) => [toast.kind, toast.message])).toEqual([["error", expect.stringMatching(/Work.*Proj/)]]);
    expect(text()).toBe("- [[A]]\n- [[B]]\n");
    dispose();
  });

  it("a group renamed elsewhere shows its new name, and a name refused as taken shows the one it got", async () => {
    const { dispose } = await onPage([b("Work", [b("[[A]]")]), b("Home")]);
    await outside([b("Office", [b("[[A]]")]), b("Home")]);
    expect(field().value).toBe("Office");
    type(field(), "Home", 4);
    await leave(field());
    expect(field().value).toBe("Home 2");
    type(field(), " ", 1);
    await leave(field());
    expect(field().value).toBe("Home 2");
    dispose();
  });

  /** Drag `from` over `over`; the list changes between the last move and the release. */
  const dragWhile = async (from: HTMLElement, over: HTMLElement, end: [number, number], change: () => Promise<void>) => {
    from.dispatchEvent(pointer("pointerdown", 10, 10));
    const prev = document.elementFromPoint;
    document.elementFromPoint = () => over;
    try {
      document.dispatchEvent(pointer("pointermove", ...end));
      await change();
      document.dispatchEvent(pointer("pointerup", ...end));
    } finally { document.elementFromPoint = prev; }
    await settle();
  };
  it.each<[string, BlockDto[], string]>([
    ["reordered", [b("[[B]]"), b("[[A]]"), b("[[C]]")], "- [[B]]\n- [[C]]\n- [[A]]\n"],
    ["longer at the top", [b("[[X]]"), b("[[A]]"), b("[[B]]"), b("[[C]]")], "- [[X]]\n- [[B]]\n- [[C]]\n- [[A]]\n"],
    ["nested, the row in a closed group", [b("Work", [b("[[A]]")], true), b("[[B]]"), b("[[C]]")], "- Work\n  collapsed:: true\n- [[B]]\n- [[C]]\n- [[A]]\n"],
    ["without the row", [b("[[B]]"), b("[[C]]")], "- [[B]]\n- [[C]]\n"],
    ["without the row it is over", [b("[[A]]"), b("[[B]]")], "- [[A]]\n- [[B]]\n"],
  ])("a drag moves the row it began on when the list is %s at the drop", async (_what, blocks, after) => {
    const { dispose, rows, layoutRows } = await onPage([b("[[A]]"), b("[[B]]"), b("[[C]]")]);
    layoutRows();
    await dragWhile(rows()[0], rows()[2], [10, 85], () => outside(blocks));
    expect(text()).toBe(after);
    dispose();
  });
  it("a drag moves the row it began on when a star's reply reorders the list", async () => {
    const { dispose, rows, layoutRows } = mount(["A", "B"]);
    let reply!: () => void;
    vi.mocked(backend().changeFavorites).mockImplementationOnce(() => new Promise((done) => { reply = () => done(["B", "A", "C"]); }));
    toggleFavorite("C");
    await settle();
    layoutRows();
    await dragWhile(rows()[0], rows()[2], [10, 85], async () => { reply(); await settle(); });
    expect(configWrites).toEqual([{ kind: "move", name: "A", before: null }]);
    dispose();
  });
});
