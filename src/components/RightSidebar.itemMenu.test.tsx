// GH #462: each right-sidebar item has a "more actions" menu with OG's entries
// (og-1.0.0 components/right_sidebar.cljs `x-menu-content`).
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../backend";
import { endEdit } from "../editorController";
import { initParser } from "../render/parse";
import { loadedPageByPath, resetStore } from "../document";
import { loadFeed, loadSingle } from "../document/workingSet";
import type { PageDto, PageRead } from "../types";
import { applySidebarSession, rightSidebar, setRightSidebar, setRightSidebarItemCollapsed } from "../ui";
import { RightSidebar } from "./RightSidebar";
import { current, resetTabsToJournals } from "../navigation";
import { openJournalsFromClick } from "../journalsNavigation";
import { CalendarJump } from "./CalendarJump";
import { PageView } from "./Page";

const page: PageDto = {
  name: "Item menu test",
  kind: "page",
  title: "Item menu test",
  pre_block: null,
  blocks: [
    { id: "im-one", raw: "One", collapsed: false, children: [] },
    { id: "im-two", raw: "Two", collapsed: false, children: [] },
  ],
};

beforeAll(async () => { await initParser(); });
afterEach(() => {
  endEdit("page-navigation");
  setRightSidebar([]);
  applySidebarSession({ right: false, items: [] });
  resetStore();
  resetTabsToJournals();
  vi.useRealTimers();
  document.body.innerHTML = "";
  localStorage.clear();
  vi.restoreAllMocks();
});

function mount() {
  loadSingle(page);
  applySidebarSession({
    right: true,
    items: [
      { kind: "page", name: page.name, pageKind: "page" },
      { kind: "block", uuid: "im-one", page: page.name, pageKind: "page" },
      { kind: "block", uuid: "im-two", page: page.name, pageKind: "page" },
    ],
  });
  vi.spyOn(backend(), "getBacklinks").mockResolvedValue([]);
  vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue([]);
  vi.spyOn(backend(), "getBlockRefCounts").mockResolvedValue({ rev: "0", counts: {} });
  const root = document.createElement("div");
  document.body.appendChild(root);
  return { root, dispose: render(() => <RightSidebar />, root) };
}

function openMenu(root: HTMLElement, index: number) {
  root.querySelectorAll<HTMLButtonElement>("[data-right-sidebar-item-actions]")[index].click();
}
function choose(action: string) {
  document.querySelector<HTMLButtonElement>(`[data-right-sidebar-item-action="${action}"]`)!.click();
}
const names = () => rightSidebar().map((item) => (item.kind === "page" ? `page:${item.name}` : item.kind === "block" ? `block:${item.uuid}` : `query:${item.scope}`));
const collapsed = () => rightSidebar().map((item) => !!item.collapsed);

describe("right sidebar per-item menu (GH #462)", () => {
  it("Close others keeps only this item, expanded", () => {
    const { root, dispose } = mount();
    try {
      setRightSidebar(rightSidebar().map((item, i) => (i === 1 ? { ...item, collapsed: true } : item)));
      openMenu(root, 1);
      choose("close-others");
      expect(names()).toEqual(["block:im-one"]);
      expect(collapsed()).toEqual([false]);
      expect(document.querySelector("[data-right-sidebar-item-action]")).toBeNull();
    } finally { dispose(); }
  });

  it("Collapse others collapses every other item and leaves this one as it was", () => {
    const { root, dispose } = mount();
    try {
      openMenu(root, 2);
      choose("collapse-others");
      expect(names()).toHaveLength(3);
      expect(collapsed()).toEqual([true, true, false]);
    } finally { dispose(); }
  });

  it("keeps only others/page actions in the item menu and bulk actions in the header", () => {
    const { root, dispose } = mount();
    try {
      openMenu(root, 0);
      expect([...document.querySelectorAll("[data-right-sidebar-item-action]")].map(el => el.getAttribute("data-right-sidebar-item-action")))
        .toEqual(["close-others", "collapse-others", "open-as-page"]);
      document.body.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
      root.querySelector<HTMLButtonElement>("[data-right-sidebar-actions]")!.click();
      const bulk = (action: string) => document.querySelector<HTMLButtonElement>(`[data-right-sidebar-action="${action}"]`)!;
      expect(bulk("collapse-all")).not.toBeNull();
      expect(bulk("expand-all")).not.toBeNull();
      expect(bulk("close-all")).not.toBeNull();
    } finally { dispose(); }
  });

  it("retains the item's own collapse toggle and close button", () => {
    const { root, dispose } = mount();
    try {
      expect(root.querySelectorAll(".rs-item .rs-close")).toHaveLength(3);
      root.querySelectorAll<HTMLButtonElement>("[data-right-sidebar-item-toggle]")[1].click();
      expect(collapsed()).toEqual([false, true, false]);
      root.querySelectorAll<HTMLButtonElement>("[data-right-sidebar-item-toggle]")[1].click();
      expect(collapsed()).toEqual([false, false, false]);
      root.querySelector<HTMLButtonElement>(".rs-item .rs-close")!.click();
      expect(names()).toEqual(["block:im-one", "block:im-two"]);
    } finally { dispose(); }
  });

  it("a lone item offers no others/all entries, and only a page item offers Open as page", () => {
    const { root, dispose } = mount();
    try {
      setRightSidebar([{ kind: "page", name: page.name, pageKind: "page" }]);
      openMenu(root, 0);
      const entries = [...document.querySelectorAll("[data-right-sidebar-item-action]")].map((el) => el.getAttribute("data-right-sidebar-item-action"));
      expect(entries).toEqual(["open-as-page"]);
      choose("open-as-page");
      expect(current().route()).toMatchObject({ kind: "page", name: page.name });
      setRightSidebar([{ kind: "block", uuid: "im-one", page: page.name, pageKind: "page" }]);
      expect(root.querySelector("[data-right-sidebar-item-actions]")).toBeNull();
    } finally { dispose(); }
  });

  it.each(["vacant Today", "vacant calendar day", "shared-title journal"] as const)(
    "opens the sidebar's %s as the same editable page", async selection => {
      vi.useFakeTimers({ toFake: ["Date"] });
      vi.setSystemTime(new Date(2026, 10, 9, 12));
      const proposed = selection !== "shared-title journal";
      const day = selection === "vacant calendar day" ? 20261112 : 20261109;
      const path = `journals/${day}.md`;
      const name = "2026-11";
      const journal: PageRead = { name, title: name, id: path, day, proposed, kind: "journal",
        pre_block: null, rev: proposed ? null : "disk",
        blocks: proposed ? [] : [{ id: "november-nine", raw: "November 9 body", collapsed: false, children: [] }] };
      loadSingle(page);
      expect(loadFeed([{ ...journal, id: "journals/20261103.md", day: 20261103, proposed: false, rev: "earlier", blocks: [] }]))
        .toBe("published");
      current().openPageTarget({ name: page.name, pageKind: "page" }, { inPlace: true });
      vi.spyOn(backend(), "journalDay").mockResolvedValue({ page: journal, journal: { day, proposed, unreadable: null } });
      vi.spyOn(backend(), "getPageByPath").mockResolvedValue(proposed ? null : journal);
      vi.spyOn(backend(), "journalContentDays").mockResolvedValue([]);
      const root = document.body.appendChild(document.createElement("div"));
      const dispose = render(() => (<>
        <button data-journals onClick={openJournalsFromClick}>Journals</button>
        <CalendarJump /><RightSidebar /><main><PageView /></main>
      </>), root);
      try {
        const shift = new MouseEvent("click", { bubbles: true, shiftKey: true });
        if (selection === "vacant calendar day") {
          root.querySelector<HTMLButtonElement>('button[title="Go to date"]')!.click();
          [...root.querySelectorAll<HTMLButtonElement>(".dp-cell")]
            .find(button => button.textContent?.trim() === "12")!.dispatchEvent(shift);
        } else root.querySelector<HTMLButtonElement>("[data-journals]")!.dispatchEvent(shift);
        await vi.waitFor(() => expect(rightSidebar()[0]).toMatchObject({ name, path, day, proposed }));
        const held = loadedPageByPath(path);
        expect(held).toBeDefined();
        setRightSidebarItemCollapsed(0, true);
        openMenu(root, 0);
        choose("open-as-page");
        expect(current().route()).toMatchObject({ name, path, day, proposed });
        expect(current().route()).not.toHaveProperty("collapsed");
        await vi.waitFor(() => {
          const target = root.querySelector<HTMLButtonElement>("main .page-trailing-block-target");
          expect(target).toBeTruthy();
          expect(loadedPageByPath(path)).toBe(held);
        });
        if (!proposed) expect(root.querySelector("main")?.textContent).toContain("November 9 body");
      } finally { dispose(); }
    },
  );
});
