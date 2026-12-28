import { maybeEditorIn } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { initParser } from "../text/parse";
import { blockRef, blockPositionRef, ensureBlockId, flushAll, isDirty, loadedPage, resetStore } from "../document";
import { bindTestHost } from "../document/host/wiring.test.support";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import { refreshPageIndex, resetPageIndex } from "../pageIndex";
import { fromRow } from "../names";
import type { PageDto, PageRead } from "../types";
import { applySidebarSession, openBlockInSidebar, rightSidebar, setRightSidebar, type SidebarItem } from "../ui";
import { RightSidebar } from "../shell/RightSidebar";
import * as ui from "../ui";
import { closeInPageFind, inPageFindMatches, openInPageFind, setInPageFindQuery } from "../inpageFind";
import { current, open } from "../navigation";
import { mainPaneRouter } from "../navigation/router";
import { resetPaneLayoutToSingle } from "../navigation/panes";
import { PageView } from "../render/Page";
import { openAsLoaded } from "./hostConflict.test.support";

const page: PageDto = {
  name: "Sidebar test",
  kind: "page",
  title: "Sidebar test",
  pre_block: null,
  blocks: [
    {
      id: "sidebar-root",
      raw: "Editable sidebar text",
      collapsed: false,
      children: [{ id: "sidebar-child", raw: "Sidebar child", collapsed: false, children: [] }],
    },
    { id: "sidebar-second", raw: "Second block", collapsed: false, children: [] },
  ],
};

beforeAll(async () => {
  await initParser();
});

afterEach(() => {
  endEdit("page-navigation");
  setRightSidebar([]);
  applySidebarSession({ rightSidebar: false, rightSidebarItems: [] });
  resetStore();
  document.body.innerHTML = "";
  localStorage.clear();
  vi.restoreAllMocks();
});

function mount(items: SidebarItem[] = [
  { kind: "page" as const, name: page.name, pageKind: "page" as const },
  { kind: "block" as const, uuid: "sidebar-second", page: page.name, pageKind: "page" as const },
], dto: PageDto = page) {
  loadSingle(dto);
  applySidebarSession({ rightSidebar: true, rightSidebarItems: items });
  vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
  vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
  vi.spyOn(backend(), "getBlockRefCounts").mockResolvedValue({ rev: "0", answer: {} });
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(() => <RightSidebar />, root);
  return { root, dispose };
}

it("gives every card its own address, which says nothing about its page and stays when the card is folded", () => {
  const host = { page: "A:B", pageKind: "journal" } as const;
  const cards: ui.SidebarItem[] = [
    { kind: "page", name: host.page, pageKind: host.pageKind },
    { kind: "page", name: " Foo ", pageKind: "page", written: true },
    { kind: "block", ...host, uuid: "b" },
    { kind: "query", scope: "page", ...host },
    { kind: "query", scope: "graph", page: "", pageKind: "page" },
  ];
  const addresses = cards.map(ui.sidebarSurface);
  expect(new Set(addresses).size).toBe(cards.length);
  for (const address of addresses) expect(address).toMatch(/^sidebar:\d+$/);
  ui.setRightSidebar(cards);
  ui.setRightSidebarItemCollapsed(0, true);
  ui.setAllRightSidebarItemsCollapsed(false);
  ui.moveRightSidebarItem(0, 4);
  expect(ui.rightSidebar().map(ui.sidebarSurface)).toEqual([...addresses.slice(1), addresses[0]]);
  ui.closeAllRightSidebarItems();
});

it("a second spelling of a page takes its card, and find searches the one shown", async () => {
  const dto = (name: string) => ({ ...page, name, title: name, blocks: [{ ...page.blocks[1], id: name, raw: "needle" }] });
  loadSingle(dto("foo"));
  const { root, dispose } = mount([], dto("Foo"));
  try {
    ui.openSidebarTarget(fromRow({ name: "foo", pageKind: "page" }));
    ui.openSidebarTarget(fromRow({ name: "Foo", pageKind: "page" }));
    for (const first of ["foo", "Foo"]) {
      ui.openSidebarTarget(fromRow({ name: first, pageKind: "page" }));
      await Promise.resolve();
      const rows = [...root.querySelectorAll<HTMLElement>("[data-sidebar-surface]")];
      const ids = ui.rightSidebar().map(ui.sidebarSurface);
      expect(ui.rightSidebar()).toMatchObject([{ kind: "page", name: first }]);
      expect(rows.map(row => row.dataset.sidebarSurface)).toEqual(ids);
      expect(ui.rightSidebarFocusRequest()).toEqual({ surface: ids[0] });
      expect(rows[0].contains(document.activeElement)).toBe(true);
      openInPageFind();
      setInPageFindQuery("needle");
      expect(inPageFindMatches().map(m => [m.blockId, m.scopeId])).toEqual([
        ["Foo", "main"], [first, ids[0]],
      ]);
      closeInPageFind({ restoreFocus: false });
    }
  } finally {
    closeInPageFind({ restoreFocus: false });
    dispose();
  }
});

it("replaces every admitted page of the same kind and spelling on placement and promotion", () => {
  const card = { kind: "page", name: "Same", pageKind: "page" } as const;
  const owners = [{ ...card, path: "one.md" }, { ...card, path: "two.md" }];
  const other = { ...card, name: "Other" };
  const chosen = { ...card, path: "chosen.md" };
  setRightSidebar([...owners, other]);
  ui.placeSidebarCard(chosen);
  expect(rightSidebar()).toEqual([{ ...chosen, collapsed: false }, other]);

  const pending = { ...card, written: true } as const;
  setRightSidebar([...owners, other, pending]);
  expect(ui.claimSidebarSlot(pending, chosen)).toBe(true);
  ui.placeSidebarCard(chosen, pending);
  expect(rightSidebar()).toEqual([other, chosen]);
});

describe("reopening a sidebar block", () => {
  const uuid = "reopened-block";
  const fileWithBlock = (name: string, id: string, raw: string): PageRead => ({
    ...page, name, title: name, id,
    blocks: [{ id: uuid, raw, collapsed: false, children: [] }],
  });
  const indexTwins = async (name: string, winner: string, other: string) => {
    vi.spyOn(backend(), "pageInventory").mockResolvedValue({ rev: "0", answer: { unreadable: [], entries: [
      { key: name.toLowerCase(), name, is_journal: false, day: null, target: { kind: "existing", id: winner, others: [other] } },
    ] } });
    await refreshPageIndex();
  };

  it.each([
    { scenario: "a same-title copy", heldPage: "Shared title", openedPage: "Shared title", heldFile: "pages/copy.md", heldExists: true },
    { scenario: "a move to another page", heldPage: "Old page", openedPage: "New page", heldFile: "pages/old.md", heldExists: true },
    { scenario: "an external file rename", heldPage: "Renamed file", openedPage: "Renamed file", heldFile: "pages/old.md", heldExists: false },
    { scenario: "restoring an empty file path", heldPage: "Restored", openedPage: "Restored", heldFile: "", heldExists: false },
  ])("a card reopened without a file shows and edits what the name opens after $scenario", async ({ heldPage, openedPage, heldFile, heldExists }) => {
    const openedFile = "pages/current-location.md";
    const openedText = "Text from the file opened by name";
    const editedText = "Edit on the reopened block";
    const opened = fileWithBlock(openedPage, openedFile, openedText);
    const held = fileWithBlock(heldPage, heldFile, "Text from the held file");
    openAsLoaded(await bindTestHost());
    const getPage = vi.spyOn(backend(), "getPage").mockImplementation(async (name) => name === openedPage ? opened : null);
    const getPageByPath = vi.spyOn(backend(), "getPageByPath").mockImplementation(async (path) => heldExists && path === heldFile ? held : null);
    const save = vi.spyOn(backend(), "pageSubmit");
    const { root, dispose } = mount([
      { kind: "block", uuid, page: heldPage, pageKind: "page", path: heldFile, collapsed: true },
    ]);

    try {
      open(fromRow({ name: openedPage, pageKind: "page", block: uuid }), "sidebar");
      const content = await vi.waitFor(() => {
        const found = root.querySelector<HTMLElement>(".rs-item-body .block-content-wrapper");
        expect(found?.textContent).toBe(openedText);
        return found!;
      });
      expect(getPage.mock.calls).toEqual([[openedPage, "page"]]);
      expect(getPageByPath).not.toHaveBeenCalled();
      expect(save).not.toHaveBeenCalled();

      content.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
      content.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
      content.click();
      const editor = await vi.waitFor(() => {
        const found = maybeEditorIn(root.querySelector(".rs-item-body")!);
        expect(found).not.toBeNull();
        return found!;
      });
      editor.input(editedText, undefined, { inputType: "insertText", data: null });
      endEdit("blur");
      await expect(flushAll()).resolves.toBe(true);
      expect(save.mock.calls.map(([, , path, dto]) => [path, dto.blocks[0].raw]))
        .toEqual([[openedFile, editedText]]);
    } finally {
      dispose();
    }
  });

  it("uses the opener's file when given and the indexed owner on a fileless open", async () => {
    const name = "Twin pages";
    const held = fileWithBlock(name, "pages/extra/twin.md", "Text from the exact twin");
    const owner = fileWithBlock(name, "pages/twin.md", "Text from the indexed twin");
    const getPage = vi.spyOn(backend(), "getPage").mockResolvedValue(owner);
    const { root, dispose } = mount([], held);
    const target = { name, pageKind: "page", block: uuid } as const;
    const body = () => root.querySelector(".rs-item-body .block-content-wrapper")?.textContent;
    try {
      await indexTwins(name, owner.id, held.id);
      open(fromRow({ ...target, path: held.id }), "sidebar");
      await expect.poll(body).toBe(held.blocks[0].raw);
      expect(getPage).not.toHaveBeenCalled();

      open(fromRow({ ...target, path: undefined }), "sidebar");
      await expect.poll(body).toBe(owner.blocks[0].raw);

      expect(loadSingle(held)).toBeNull();
      await expect.poll(body).toBe(held.blocks[0].raw);
      expect(getPage.mock.calls).toEqual([[name, "page"]]);
    } finally {
      dispose();
      resetPageIndex();
    }
  });

  it("leaves a same-title file in place when a fileless read would replace an active edit", async () => {
    const name = "Busy twin";
    const winner = fileWithBlock(name, "pages/busy-twin.md", "Opened block");
    const other = { ...fileWithBlock(name, "pages/extra/busy-twin.md", ""), blocks: [page.blocks[0]] };
    const getPage = vi.spyOn(backend(), "getPage").mockResolvedValue(winner);
    const { dispose } = mount([], other);
    try {
      await indexTwins(name, winner.id, other.id);
      startEditing(other.blocks[0].id, 0);
      open(fromRow({ name, pageKind: "page", block: uuid, path: undefined }), "sidebar");
      await expect.poll(() => getPage.mock.calls).toEqual([[name, "page"]]);
      await expect.poll(() => document.body.textContent).toContain("This block is no longer available.");
      expect(document.body.textContent).not.toContain(winner.blocks[0].raw);
      expect(loadedPage(name)?.id).toBe(other.id);
      expect(editingId()).toBe(other.blocks[0].id);
    } finally {
      dispose();
      resetPageIndex();
    }
  });

  it("uses the loaded page on a fileless open before the index arrives", async () => {
    const held = fileWithBlock("Before inventory", "pages/twin.md", "Already loaded text");
    resetPageIndex();
    const getPage = vi.spyOn(backend(), "getPage");
    const { root, dispose } = mount([], held);
    try {
      open(fromRow({ name: held.name, pageKind: "page", block: uuid, path: undefined }), "sidebar");
      await expect.poll(() => root.querySelector(".rs-item-body .block-content-wrapper")?.textContent).toBe(held.blocks[0].raw);
      expect(getPage).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it("an opened block replaces a card held by position", async () => {
    const file = "pages/Sidebar test.md";
    const restored = { ...page, id: file };
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(restored);
    const { root, dispose } = mount([
      { kind: "block", uuid: "sidebar-second", page: page.name, pageKind: "page", path: file, blockPos: [0], collapsed: true },
    ], { ...page, name: "Other page", title: "Other page", blocks: [] });
    try {
      expect(rightSidebar()[0]).toMatchObject({ blockPos: [0] });
      open(fromRow({ name: page.name, pageKind: "page", block: "sidebar-second", path: file }), "sidebar");
      await expect.poll(() => root.querySelector(".rs-item-body .block-content-wrapper")?.textContent).toBe("Second block");
      expect(rightSidebar()).toHaveLength(1);
    } finally {
      dispose();
    }
  });
});

describe("right sidebar collection disclosures", () => {
  it("names the source page above an opened block (GH #640)", async () => {
    const { root, dispose } = mount([
      { kind: "block", uuid: "sidebar-second", page: page.name, pageKind: "page" },
    ]);
    try {
      await expect.poll(() => root.querySelector(".rs-item-title")?.textContent).toBe(page.name);
      expect(document.body.textContent).toContain("Second block");
      root.querySelector<HTMLElement>(".rs-item-title")!.click();
      expect(current().route()).toMatchObject({ kind: "page", name: page.name });
    } finally {
      dispose();
    }
  });

  it("opens a sidebar page title here on Shift-click, its sidebar destination having no meaning there", async () => {
    const { root, dispose } = mount([{ kind: "page", name: page.name, pageKind: "page" }]);
    try {
      const title = await vi.waitFor(() => {
        const element = root.querySelector<HTMLElement>(".rs-item-title");
        expect(element?.textContent).toBe(page.name);
        return element!;
      });
      title.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey: true }));
      expect(current().route()).toMatchObject({ kind: "page", name: page.name });
      expect(rightSidebar()).toHaveLength(1);
    } finally {
      dispose();
    }
  });

  it("opens a block crumb's middle-click in a background tab and keeps the sidebar item", async () => {
    let leaf = { id: "mid-leaf", raw: "Leaf", collapsed: false, children: [] as PageDto["blocks"] };
    leaf = { id: "mid-parent", raw: "Parent", collapsed: false, children: [leaf] };
    const { root, dispose } = mount([{ kind: "block", uuid: "mid-leaf", page: page.name, pageKind: "page" }], { ...page, blocks: [leaf] });
    try {
      const crumb = await vi.waitFor(() => {
        const element = root.querySelector<HTMLElement>(".rs-crumb");
        expect(element?.textContent).toBe("Parent");
        return element!;
      });
      const tabs = current().tabs().length;
      crumb.dispatchEvent(new MouseEvent("auxclick", { bubbles: true, cancelable: true, button: 1 }));
      expect(rightSidebar()).toEqual([expect.objectContaining({ kind: "block", uuid: "mid-leaf" })]);
      expect(current().tabs()).toHaveLength(tabs + 1);
      expect(current().tabs().at(-1)!.history[0]).toMatchObject({ kind: "page", name: page.name, block: "mid-parent" });
    } finally {
      dispose();
    }
  });

  it("shows the opened block's ancestors after its page, nearest three after an ellipsis, rendered (GH #640)", async () => {
    let leaf = { id: "deep-leaf", raw: "Leaf itself", collapsed: false, children: [] as PageDto["blocks"] };
    for (const [id, raw] of [["deep-4", "Fourth **bold**"], ["deep-3", "Third"], ["deep-2", "Second"], ["deep-1", "First"]] as const)
      leaf = { id, raw, collapsed: false, children: [leaf] };
    const deep: PageDto = { ...page, blocks: [leaf] };
    const { root, dispose } = mount([{ kind: "block", uuid: "deep-leaf", page: page.name, pageKind: "page" }], deep);
    try {
      await expect.poll(() => root.querySelectorAll(".rs-crumb").length).toBe(3);
      const crumbs = [...root.querySelectorAll(".rs-crumb")].map((el) => el.textContent);
      expect(crumbs).toEqual(["Second", "Third", "Fourth bold"]);
      expect(root.querySelector(".rs-item-crumbs strong")?.textContent).toBe("bold");
      expect(root.querySelector(".rs-crumb-more")).not.toBeNull();
      expect(root.querySelector(".rs-item-title")?.textContent).toBe(page.name);
      expect(root.querySelector(".rs-item-crumbs")?.textContent).not.toContain("Leaf itself");
      (root.querySelectorAll(".rs-crumb")[1] as HTMLElement).click();
      expect(rightSidebar()).toHaveLength(1);
      expect(rightSidebar()[0]).toMatchObject({ kind: "block", page: page.name });
      await expect.poll(() => [...root.querySelectorAll(".rs-crumb")].map((el) => el.textContent)).toEqual(["First", "Second"]);
      expect(root.querySelector(".rs-crumb-more")).toBeNull();
    } finally {
      dispose();
    }
  });

  it("keeps the page label and missing-block notice for a deleted sidebar target (GH #640)", async () => {
    const { root, dispose } = mount([
      { kind: "block", uuid: "deleted-block", page: page.name, pageKind: "page" },
    ]);
    try {
      await expect.poll(() => document.body.textContent).toContain("This block is no longer available.");
      expect(root.querySelector(".rs-item-title")?.textContent).toBe(page.name);
    } finally {
      dispose();
    }
  });

  it("opening a fresh block in the sidebar writes nothing and stores its position, not an id", async () => {
    await bindTestHost();
    const save = vi.spyOn(backend(), "pageSubmit");
    loadSingle({
      ...page,
      blocks: [{ id: "bfresh-sidebar", raw: "Fresh sidebar target", collapsed: false, children: [] }],
    });

    openBlockInSidebar(blockPositionRef(blockRef("bfresh-sidebar")));

    expect(rightSidebar()[0]).toMatchObject({ kind: "block", page: page.name, pageKind: "page", blockPos: [0] });
    expect(doc.byId["bfresh-sidebar"].raw).toBe("Fresh sidebar target");
    expect(save).not.toHaveBeenCalled();
    expect(isDirty(page.name)).toBe(false);
  });

  it("Copy block ref on a sidebar block still stamps its durable UUID", async () => {
    const uuid = "12345678-1234-4234-8234-123456789abc";
    vi.spyOn(crypto, "randomUUID").mockReturnValue(uuid);
    await bindTestHost();
    loadSingle({
      ...page,
      blocks: [{ id: "bfresh-sidebar", raw: "Fresh sidebar target", collapsed: false, children: [] }],
    });
    expect(await ensureBlockId("bfresh-sidebar")).toBe(uuid);
    expect(doc.byId["bfresh-sidebar"].raw).toBe(`Fresh sidebar target\nid:: ${uuid}`);
  });

  it("resolves a durable Org sidebar UUID to its transient live store node", async () => {
    const uuid = "12345678-1234-4234-8234-123456789abc";
    const transient = "bfresh-org-sidebar";
    const orgPage: PageRead = {
      name: "2026-07-22",
      kind: "journal",
      title: "Wednesday, 22 July 2026",
      pre_block: null,
      format: "org",
      id: "journals/2026_07_22.org",
      blocks: [{
        id: transient,
        raw: `Fresh Org target\n:PROPERTIES:\n:id: ${uuid}\n:END:`,
        collapsed: false,
        children: [],
      }],
    };
    loadSingle(orgPage);
    applySidebarSession({
      rightSidebar: true,
      rightSidebarItems: [{
        kind: "block",
        uuid,
        page: orgPage.name,
        pageKind: "journal",
        path: orgPage.id,
      }],
    });
    vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getBlockRefCounts").mockResolvedValue({ rev: "0", answer: {} });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <RightSidebar />, root);

    try {
      await vi.waitFor(() => {
        expect(root.querySelector(`[data-block-id="${transient}"]`)).not.toBeNull();
        expect(document.body.textContent).toContain("Fresh Org target");
      });
    } finally {
      dispose();
    }
  });

  it("replaces a same-name loaded page with the sidebar item's exact physical owner", async () => {
    loadSingle({ ...page, id: "pages/Sidebar test.md" });
    applySidebarSession({
      rightSidebar: true,
      rightSidebarItems: [{
        kind: "page",
        name: page.name,
        pageKind: "page",
        path: "pages/duplicates/Sidebar test.md",
      }],
    });
    const exact: PageRead = {
      ...page,
      id: "pages/duplicates/Sidebar test.md",
      blocks: [{ id: "exact-root", raw: "Noncanonical exact content", collapsed: false, children: [] }],
    };
    const getPage = vi.spyOn(backend(), "getPage").mockResolvedValue(null);
    const getPageByPath = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(exact);
    vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getBlockRefCounts").mockResolvedValue({ rev: "0", answer: {} });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <RightSidebar />, root);

    try {
      await vi.waitFor(() => {
        expect(document.body.textContent).toContain("Noncanonical exact content");
        expect(loadedPage(page.name)?.id).toBe("pages/duplicates/Sidebar test.md");
      });
      expect(getPageByPath).toHaveBeenCalledWith("pages/duplicates/Sidebar test.md");
      expect(getPage).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it("adopts the canonical page name for a restored mixed-case sidebar item", async () => {
    const canonical = { ...page, name: "page1", title: "page1" };
    applySidebarSession({
      rightSidebar: true,
      rightSidebarItems: [{ kind: "page", name: "Page1", pageKind: "page" }],
    });
    vi.spyOn(backend(), "getPage").mockResolvedValue(canonical as PageRead);
    vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getBlockRefCounts").mockResolvedValue({ rev: "0", answer: {} });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <RightSidebar />, root);

    try {
      await vi.waitFor(() => {
        expect(rightSidebar()[0]).toMatchObject({ kind: "page", name: "page1" });
        expect(document.body.textContent).toContain("Editable sidebar text");
      });
    } finally {
      dispose();
    }
  });

  it("keeps a real sidebar Block disclosure separate from the sidebar item's disclosure", async () => {
    const { root, dispose } = mount([
      { kind: "page", name: page.name, pageKind: "page" },
    ]);
    try {
      const parentToggle = await vi.waitFor(() => {
        const found = root.querySelector<HTMLElement>(
          '[data-block-id="sidebar-root"] > .block-main .collapse-toggle.has-children'
        );
        expect(found).not.toBeNull();
        expect(root.querySelector('[data-block-id="sidebar-child"] > .block-main .collapse-toggle:not(.has-children)')).not.toBeNull();
        expect(root.querySelectorAll('[data-block-id="sidebar-root"] > .block-main .collapse-toggle.has-children')).toHaveLength(1);
        return found!;
      });
      const itemToggle = root.querySelector<HTMLButtonElement>("[data-right-sidebar-item-toggle]")!;
      expect(itemToggle.getAttribute("aria-expanded")).toBe("true");
      expect(root.querySelector(".rs-item-body")).not.toBeNull();

      parentToggle.click();
      await vi.waitFor(() => expect(root.querySelector('[data-block-id="sidebar-child"]')).toBeNull());
      expect(root.querySelector(".rs-item-body")).not.toBeNull();
      expect(itemToggle.getAttribute("aria-expanded")).toBe("true");

      root.querySelector<HTMLElement>('[data-block-id="sidebar-root"] > .block-main .collapse-toggle.has-children')!.click();
      await vi.waitFor(() => expect(root.querySelector('[data-block-id="sidebar-child"]')).not.toBeNull());
    } finally {
      dispose();
    }
  });

  it("collapses items independently and offers collapse, expand, and close all", async () => {
    const { root, dispose } = mount();
    try {
      const toggles = await vi.waitFor(() => {
        const found = root.querySelectorAll<HTMLButtonElement>("[data-right-sidebar-item-toggle]");
        expect(found).toHaveLength(2);
        return [...found];
      });
      expect(toggles[0].getAttribute("aria-expanded")).toBe("true");
      expect(toggles[0].getAttribute("aria-controls")).toBeTruthy();
      expect(root.querySelectorAll(".rs-item-body")).toHaveLength(2);

      toggles[0].focus();
      toggles[0].click();
      await Promise.resolve();
      expect(root.querySelector("[data-right-sidebar-item-toggle]")?.getAttribute("aria-expanded")).toBe("false");
      expect(document.activeElement).toBe(root.querySelector("[data-right-sidebar-item-toggle]"));
      expect(root.querySelectorAll(".rs-item-body")).toHaveLength(1);

      root.querySelector<HTMLButtonElement>("[data-right-sidebar-actions]")!.click();
      document.querySelector<HTMLButtonElement>('[data-right-sidebar-action="collapse-all"]')!.click();
      expect(root.querySelectorAll(".rs-item-body")).toHaveLength(0);
      expect(rightSidebar().every((item) => item.collapsed)).toBe(true);

      root.querySelector<HTMLButtonElement>("[data-right-sidebar-actions]")!.click();
      document.querySelector<HTMLButtonElement>('[data-right-sidebar-action="expand-all"]')!.click();
      expect(root.querySelectorAll(".rs-item-body")).toHaveLength(2);
      expect(rightSidebar().every((item) => !item.collapsed)).toBe(true);

      root.querySelector<HTMLButtonElement>("[data-right-sidebar-actions]")!.click();
      document.querySelector<HTMLButtonElement>('[data-right-sidebar-action="close-all"]')!.click();
      expect(rightSidebar()).toEqual([]);
      expect(document.body.textContent).toContain("Nothing open");
    } finally {
      dispose();
    }
  });

  it("commits and exits an active sidebar editor before its body unmounts", async () => {
    const { root, dispose } = mount([
      { kind: "block", uuid: "sidebar-root", page: page.name, pageKind: "page" },
    ]);
    try {
      const content = await vi.waitFor(() => {
        const found = root.querySelector<HTMLElement>(".rs-item-body .block-content-wrapper");
        expect(found).not.toBeNull();
        return found!;
      });
      content.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
      content.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
      content.click();
      const editor = await vi.waitFor(() => {
        const found = maybeEditorIn(root.querySelector(".rs-item-body")!);
        expect(found).not.toBeNull();
        return found!;
      });
      editor.input("Committed before collapse", undefined, { inputType: "insertText", data: null });
      expect(editingId()).toBe("sidebar-root");

      root.querySelector<HTMLButtonElement>("[data-right-sidebar-item-toggle]")!.click();

      expect(root.querySelector(".rs-item-body")).toBeNull();
      expect(editingId()).toBeNull();
      expect(doc.byId["sidebar-root"].raw).toBe("Committed before collapse");
    } finally {
      dispose();
    }
  });
});

// GH #358: a block explicitly parked in the right sidebar is the ROOT of that
// view — its children must render regardless of the source outline's
// persisted collapsed flag (the zoomed view's forceExpandedRoot contract),
// while descendant collapse states stay respected.
describe("right sidebar collapsed-source block (GH #358)", () => {
  const collapsedPage: PageDto = {
    name: "Collapsed source",
    kind: "page",
    title: "Collapsed source",
    pre_block: null,
    blocks: [
      {
        id: "parked-parent",
        raw: "Parked parent",
        collapsed: true, // hidden in the main outline — must not matter here
        children: [
          { id: "parked-child-1", raw: "Child one", collapsed: false, children: [] },
          {
            id: "parked-child-2",
            raw: "Child two",
            collapsed: true, // descendant collapse stays respected
            children: [{ id: "parked-grandchild", raw: "Grandchild", collapsed: false, children: [] }],
          },
        ],
      },
      { id: "unrelated", raw: "Unrelated", collapsed: false, children: [] },
    ],
  };

  function mountParked() {
    loadSingle(collapsedPage);
    applySidebarSession({
      rightSidebar: true,
      rightSidebarItems: [{ kind: "block", uuid: "parked-parent", page: collapsedPage.name, pageKind: "page" }],
    });
    vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getBlockRefCounts").mockResolvedValue({ rev: "0", answer: {} });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <RightSidebar />, root);
    return { root, dispose };
  }

  it("renders the parked block's children despite its collapsed source state", async () => {
    const { root, dispose } = mountParked();
    try {
      await vi.waitFor(() => {
        expect(root.querySelector('.rs-item-body .ls-block[data-block-id="parked-child-1"]')).not.toBeNull();
        expect(root.querySelector('.rs-item-body .ls-block[data-block-id="parked-child-2"]')).not.toBeNull();
      });
      // …while the descendant's own collapsed state is honored.
      expect(root.querySelector('.rs-item-body .ls-block[data-block-id="parked-grandchild"]')).toBeNull();
      // The main outline's durable state is untouched.
      expect(doc.byId["parked-parent"].collapsed).toBe(true);
      expect(doc.byId["parked-child-2"].collapsed).toBe(true);
    } finally {
      dispose();
    }
  });
});

describe("right sidebar page with nothing to type into (GH #483)", () => {
  it("GH #524 offers a caret when the page has no file yet", async () => {
    vi.spyOn(backend(), "getPage").mockResolvedValue(null);
    const save = vi.spyOn(backend(), "pageSubmit");
    const { root, dispose } = mount([{ kind: "page", name: "Fileless page", pageKind: "page" }]);
    try {
      await vi.waitFor(() => expect(root.querySelector(".right-sidebar .ls-block")).not.toBeNull());
      expect(isDirty("Fileless page")).toBe(false);
      expect(save).not.toHaveBeenCalled();
      root.querySelector<HTMLButtonElement>(".page-trailing-block-target")!.click();
      await vi.waitFor(() => expect(doc.byId[editingId()!]?.page).toBe("Fileless page"));
    } finally { dispose(); }
  });
  it("does not invent a page when its exact sidebar file disappeared", async () => {
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(null);
    const { root, dispose } = mount([{ kind: "page", name: "Missing pinned page", pageKind: "page", path: "pages/Missing pinned page.md" }]);
    try {
      await vi.waitFor(() => expect(backend().getPageByPath).toHaveBeenCalledWith("pages/Missing pinned page.md"));
      await new Promise<void>(resolve => queueMicrotask(resolve));
      expect(loadedPage("Missing pinned page")).toBeUndefined();
      expect(root.querySelector(".right-sidebar .ls-block")).toBeNull();
    } finally { dispose(); }
  });
  it("keeps a sidebar read error visible instead of creating an empty page", async () => {
    vi.spyOn(backend(), "getPage").mockRejectedValue(new Error("read failed"));
    const { root, dispose } = mount([{ kind: "page", name: "Unreadable page", pageKind: "page" }]);
    try {
      await vi.waitFor(() => expect(document.body.textContent).toContain("Could not load this sidebar page"));
      expect(loadedPage("Unreadable page")).toBeUndefined();
      expect(root.querySelector(".right-sidebar .ls-block")).toBeNull();
    } finally { dispose(); }
  });
  // The reporter's exact conditional — "If I add any text on this page in the
  // first place and AFTER that open it in the Sidebar, I can continue to edit"
  // — is the tell. A page shown ONLY in the sidebar never ran the main pane's
  // re-seed effect, so a page with no body rendered an empty box: no bullet, no
  // trailing target, nothing to put a caret in. The two shapes below are the
  // same defect: no roots at all, and a page whose only root is its properties.
  const noBlocks: PageDto = {
    name: "Blank sidebar page", kind: "page", title: "Blank sidebar page", pre_block: null, blocks: [],
  };
  const propertiesOnly: PageDto = {
    name: "Properties only page",
    kind: "page",
    title: "Properties only page",
    pre_block: null,
    blocks: [{ id: "props-only-root", raw: "type:: reference\nstatus:: open", collapsed: false, children: [] }],
  };

  function mountOnly(dto: PageDto) {
    loadSingle(dto);
    applySidebarSession({ rightSidebar: true, rightSidebarItems: [{ kind: "page", name: dto.name, pageKind: "page" }] });
    vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getBlockRefCounts").mockResolvedValue({ rev: "0", answer: {} });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <RightSidebar />, root);
    return { root, dispose };
  }

  async function expectCaretAvailable(dto: PageDto) {
    const { root, dispose } = mountOnly(dto);
    try {
      const body = await vi.waitFor(() => {
        const found = root.querySelector<HTMLElement>(".rs-item-body");
        expect(found).not.toBeNull();
        return found!;
      });

      // Something editable must exist without the user first visiting the page
      // in the main pane.
      const target = body.querySelector<HTMLButtonElement>(".page-trailing-block-target");
      expect(target, "no trailing block target in the sidebar body").not.toBeNull();

      target!.click();
      await vi.waitFor(() => expect(editingId()).not.toBeNull());
      expect(doc.byId[editingId()!].page).toBe(dto.name);
      expect(doc.byId[editingId()!].raw).toBe("");
    } finally {
      dispose();
    }
  }

  it("offers a caret for a page with no blocks at all", async () => {
    await expectCaretAvailable(noBlocks);
  });

  it("offers a caret for a page whose only block is its properties", async () => {
    await expectCaretAvailable(propertiesOnly);
  });
});

describe("read-identity adoption in right sidebar (adoptPageRead)", () => {
  const settle = async (n = 25) => {
    for (let i = 0; i < n; i++) await Promise.resolve();
    await new Promise((r) => setTimeout(r, 0));
    for (let i = 0; i < 10; i++) await Promise.resolve();
  };

  const mockRefsEmpty = () => {
    vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
    vi.spyOn(backend(), "getBlockRefCounts").mockResolvedValue({ rev: "0", answer: {} });
  };

  it("C4: adopts externally retitled page card + pane and calls followPageIdentity once", async () => {
    await bindTestHost();
    mockRefsEmpty();
    const retitled: PageRead = {
      name: "Retitled Org", kind: "page", title: "Retitled Org", id: "pages/org-sink.org", rev: "2", format: "org",
      pre_block: null, blocks: [{ id: "b-c4", raw: "Body C4", collapsed: false, children: [] }],
    };
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(retitled);
    const follow = vi.spyOn(backend(), "followPageIdentity").mockResolvedValue({ name: "Retitled Org", home_page: null });
    resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });
    mainPaneRouter.openPageTarget(fromRow({ name: "org-sink", pageKind: "page", path: "pages/org-sink.org" }));
    applySidebarSession({ rightSidebar: true, rightSidebarItems: [{ kind: "page", name: "org-sink", pageKind: "page", path: "pages/org-sink.org" }] });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <RightSidebar />, root);
    try {
      await vi.waitFor(() => expect(document.body.textContent).toContain("Body C4"));
      await settle();
      expect(rightSidebar()).toEqual([{ kind: "page", name: "Retitled Org", pageKind: "page", path: "pages/org-sink.org" }]);
      expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: "Retitled Org", path: "pages/org-sink.org" });
      expect(follow).toHaveBeenCalledTimes(1);
    } finally { dispose(); }
  });

  it("C4e: editing an adopted sidebar card writes to the adopted physical file", async () => {
    const host = await bindTestHost();
    openAsLoaded(host);
    mockRefsEmpty();
    const retitled: PageRead = {
      name: "Retitled Org", kind: "page", title: "Retitled Org", id: "pages/org-sink.org", rev: "2", format: "org",
      pre_block: null, blocks: [{ id: "b-c4e", raw: "Body C4e", collapsed: false, children: [] }],
    };
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(retitled);
    const follow = vi.spyOn(backend(), "followPageIdentity").mockResolvedValue({ name: "Retitled Org", home_page: null });
    const submitted: { key: string; name: string; raw: string | null }[] = [];
    const origSubmit = backend().pageSubmit.bind(backend());
    vi.spyOn(backend(), "pageSubmit").mockImplementation(async (...args) => {
      submitted.push({ key: args[2], name: args[3].name, raw: args[3].blocks[0]?.raw ?? null });
      return origSubmit(...args);
    });
    applySidebarSession({ rightSidebar: true, rightSidebarItems: [{ kind: "page", name: "org-sink", pageKind: "page", path: "pages/org-sink.org" }] });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <RightSidebar />, root);
    try {
      const wrapper = await vi.waitFor(() => {
        const el = root.querySelector<HTMLElement>(".rs-item-body .block-content-wrapper");
        expect(el?.textContent).toContain("Body C4e");
        return el!;
      });
      wrapper.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
      wrapper.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
      wrapper.click();
      const editor = await vi.waitFor(() => {
        const found = maybeEditorIn(root.querySelector(".rs-item-body")!);
        expect(found).not.toBeNull();
        return found!;
      });
      editor.input("Body C4e!", undefined, { inputType: "insertText", data: "!" });
      endEdit("blur");
      await expect(flushAll()).resolves.toBe(true);
      expect(submitted).toEqual([{ key: "pages/org-sink.org", name: "Retitled Org", raw: "Body C4e!" }]);
      expect(follow).toHaveBeenCalledTimes(1);
    } finally { dispose(); }
  });

  it("C5: adopts path-pinned case spelling without writing config", async () => {
    await bindTestHost();
    mockRefsEmpty();
    const canonical: PageRead = {
      name: "Formula1", kind: "page", title: "Formula1", id: "pages/Formula1.md", rev: "2", format: "md",
      pre_block: null, blocks: [{ id: "b-c5", raw: "Body C5", collapsed: false, children: [] }],
    };
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(canonical);
    const follow = vi.spyOn(backend(), "followPageIdentity");
    applySidebarSession({ rightSidebar: true, rightSidebarItems: [{ kind: "page", name: "Formula1", pageKind: "page", path: "Pages/Formula1.md" }] });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <RightSidebar />, root);
    try {
      await vi.waitFor(() => expect(document.body.textContent).toContain("Body C5"));
      await settle();
      expect(rightSidebar()).toEqual([{ kind: "page", name: "Formula1", pageKind: "page", path: "pages/Formula1.md" }]);
      expect(follow).not.toHaveBeenCalled();
    } finally { dispose(); }
  });

  it("C6: corrects a pathless page card kind while leaving a pathed twin untouched", async () => {
    await bindTestHost();
    mockRefsEmpty();
    const diskPage: PageRead = {
      name: "2026-06-12", kind: "page", title: "2026-06-12", id: "pages/2026-06-12.md", rev: "2", format: "md",
      pre_block: null, blocks: [{ id: "b-c6", raw: "Body C6", collapsed: false, children: [] }],
    };
    const twinDisk: PageRead = {
      name: "2026-06-12", kind: "journal", title: "2026-06-12", id: "journals/2026_06_12.md", rev: "2", format: "md",
      pre_block: null, blocks: [{ id: "b-c6t", raw: "Twin C6", collapsed: false, children: [] }],
    };
    vi.spyOn(backend(), "getPage").mockResolvedValue(diskPage);
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(twinDisk);
    const follow = vi.spyOn(backend(), "followPageIdentity");
    const pathedTwin = { kind: "page" as const, name: "2026-06-12", pageKind: "journal" as const, path: "journals/2026_06_12.md" };
    applySidebarSession({ rightSidebar: true, rightSidebarItems: [{ kind: "page", name: "2026-06-12", pageKind: "journal" }, pathedTwin] });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <RightSidebar />, root);
    try {
      await vi.waitFor(() => expect(document.body.textContent).toContain("Body C6"));
      await settle();
      expect(rightSidebar()).toEqual([
        { kind: "page", name: "2026-06-12", pageKind: "page" },
        pathedTwin,
      ]);
      expect(follow).not.toHaveBeenCalled();
    } finally { dispose(); }
  });

  it("C10-C12: block cards share adoptPageRead for retitle, path-case, and pathless kind", async () => {
    await bindTestHost();
    mockRefsEmpty();
    // C10: block card retitle
    const retitled: PageRead = {
      name: "Retitled Org", kind: "page", title: "Retitled Org", id: "pages/org-sink.org", rev: "2", format: "org",
      pre_block: null, blocks: [{ id: "u-c10", raw: "Block C10", collapsed: false, children: [] }],
    };
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(retitled);
    const follow = vi.spyOn(backend(), "followPageIdentity").mockResolvedValue({ name: "Retitled Org", home_page: null });
    applySidebarSession({ rightSidebar: true, rightSidebarItems: [{ kind: "block", uuid: "u-c10", page: "org-sink", pageKind: "page", path: "pages/org-sink.org" }] });
    let root = document.createElement("div");
    document.body.appendChild(root);
    let dispose = render(() => <RightSidebar />, root);
    try {
      await vi.waitFor(() => expect(document.body.textContent).toContain("Block C10"));
      await settle();
      expect(rightSidebar()).toEqual([{ kind: "block", uuid: "u-c10", page: "Retitled Org", pageKind: "page", path: "pages/org-sink.org" }]);
      expect(follow).toHaveBeenCalledTimes(1);
    } finally { dispose(); }

    // C11: block card path-case without config write
    vi.restoreAllMocks();
    resetStore();
    document.body.innerHTML = "";
    await bindTestHost();
    mockRefsEmpty();
    const canonical: PageRead = {
      name: "Formula1", kind: "page", title: "Formula1", id: "pages/Formula1.md", rev: "2", format: "md",
      pre_block: null, blocks: [{ id: "u-c11", raw: "Block C11", collapsed: false, children: [] }],
    };
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(canonical);
    const followCase = vi.spyOn(backend(), "followPageIdentity");
    applySidebarSession({ rightSidebar: true, rightSidebarItems: [{ kind: "block", uuid: "u-c11", page: "Formula1", pageKind: "page", path: "Pages/Formula1.md" }] });
    root = document.createElement("div");
    document.body.appendChild(root);
    dispose = render(() => <RightSidebar />, root);
    try {
      await vi.waitFor(() => expect(document.body.textContent).toContain("Block C11"));
      await settle();
      expect(rightSidebar()).toEqual([{ kind: "block", uuid: "u-c11", page: "Formula1", pageKind: "page", path: "pages/Formula1.md" }]);
      expect(followCase).not.toHaveBeenCalled();
    } finally { dispose(); }

    // C12: block card pathless kind keeping pathed twin
    vi.restoreAllMocks();
    resetStore();
    document.body.innerHTML = "";
    await bindTestHost();
    mockRefsEmpty();
    const diskPage: PageRead = {
      name: "2026-06-12", kind: "page", title: "2026-06-12", id: "pages/2026-06-12.md", rev: "2", format: "md",
      pre_block: null, blocks: [{ id: "u-c12", raw: "Block C12", collapsed: false, children: [] }],
    };
    const twinDisk: PageRead = {
      name: "2026-06-12", kind: "journal", title: "2026-06-12", id: "journals/2026_06_12.md", rev: "2", format: "md",
      pre_block: null, blocks: [{ id: "b-c12t", raw: "Twin C12", collapsed: false, children: [] }],
    };
    vi.spyOn(backend(), "getPage").mockResolvedValue(diskPage);
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(twinDisk);
    const followKind = vi.spyOn(backend(), "followPageIdentity");
    const pathedTwin = { kind: "page" as const, name: "2026-06-12", pageKind: "journal" as const, path: "journals/2026_06_12.md" };
    applySidebarSession({ rightSidebar: true, rightSidebarItems: [{ kind: "block", uuid: "u-c12", page: "2026-06-12", pageKind: "journal" }, pathedTwin] });
    root = document.createElement("div");
    document.body.appendChild(root);
    dispose = render(() => <RightSidebar />, root);
    try {
      await vi.waitFor(() => expect(document.body.textContent).toContain("Block C12"));
      await settle();
      expect(rightSidebar()).toEqual([
        { kind: "block", uuid: "u-c12", page: "2026-06-12", pageKind: "page" },
        pathedTwin,
      ]);
      expect(followKind).not.toHaveBeenCalled();
    } finally { dispose(); }
  });

  it("C13: concurrent pane and sidebar retitle calls followPageIdentity once", async () => {
    await bindTestHost();
    mockRefsEmpty();
    const retitled: PageRead = {
      name: "Retitled Org", kind: "page", title: "Retitled Org", id: "pages/org-sink.org", rev: "2", format: "org",
      pre_block: null, blocks: [{ id: "b-c13", raw: "Body C13", collapsed: false, children: [] }],
    };
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(retitled);
    const follow = vi.spyOn(backend(), "followPageIdentity").mockResolvedValue({ name: "Retitled Org", home_page: null });
    resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });
    mainPaneRouter.openPageTarget(fromRow({ name: "org-sink", pageKind: "page", path: "pages/org-sink.org" }));
    applySidebarSession({ rightSidebar: true, rightSidebarItems: [{ kind: "page", name: "org-sink", pageKind: "page", path: "pages/org-sink.org" }] });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <><PageView /><RightSidebar /></>, root);
    try {
      await vi.waitFor(() => expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: "Retitled Org", path: "pages/org-sink.org" }));
      await settle();
      expect(rightSidebar()).toEqual([{ kind: "page", name: "Retitled Org", pageKind: "page", path: "pages/org-sink.org" }]);
      expect(document.body.textContent).toContain("Body C13");
      expect(follow).toHaveBeenCalledTimes(1);
    } finally { dispose(); }
  });

  it("C14 (H7): sidebar retitle during active pane edit keeps editor text intact with one working-set copy and zero writes", async () => {
    await bindTestHost();
    mockRefsEmpty();
    const initial: PageRead = {
      name: "org-sink", kind: "page", title: "org-sink", id: "pages/org-sink.org", rev: "1", format: "org",
      pre_block: null, blocks: [{ id: "b-c14", raw: "Pane original C14", collapsed: false, children: [] }],
    };
    const retitled: PageRead = {
      name: "Retitled Org", kind: "page", title: "Retitled Org", id: "pages/org-sink.org", rev: "2", format: "org",
      pre_block: null, blocks: [{ id: "b-c14-ext", raw: "External retitled C14", collapsed: false, children: [] }],
    };
    let releaseSidebarRead!: (dto: PageRead) => void;
    let calls = 0;
    vi.spyOn(backend(), "getPageByPath").mockImplementation(() => {
      calls++;
      if (calls === 1) return Promise.resolve(initial);
      if (calls === 2) return new Promise<PageRead>((resolve) => { releaseSidebarRead = resolve; });
      return Promise.resolve(retitled);
    });
    const follow = vi.spyOn(backend(), "followPageIdentity");
    const submit = vi.spyOn(backend(), "pageSubmit");
    resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });
    mainPaneRouter.openPageTarget(fromRow({ name: "org-sink", pageKind: "page", path: "pages/org-sink.org" }));
    applySidebarSession({ rightSidebar: true, rightSidebarItems: [{ kind: "page", name: "org-sink", pageKind: "page", path: "pages/org-sink.org" }] });
    const root = document.createElement("div");
    const paneHost = document.createElement("div");
    const sideHost = document.createElement("div");
    root.append(paneHost, sideHost);
    document.body.appendChild(root);
    const disposePane = render(() => <PageView />, paneHost);
    const disposeSide = render(() => <RightSidebar />, sideHost);
    try {
      await vi.waitFor(() => {
        expect(paneHost.textContent).toContain("Pane original C14");
        expect(typeof releaseSidebarRead).toBe("function");
      });
      const wrapper = paneHost.querySelector<HTMLElement>(".block-content-wrapper")!;
      wrapper.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
      wrapper.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
      wrapper.click();
      const editor = await vi.waitFor(() => {
        const found = maybeEditorIn(paneHost);
        expect(found).not.toBeNull();
        return found!;
      });
      const editedText = "Pane editing C14 unsaved";
      editor.input(editedText, undefined, { inputType: "insertText", data: editedText });

      releaseSidebarRead(retitled);
      await settle();

      expect(maybeEditorIn(paneHost)?.value()).toBe(editedText);
      expect(doc.byId["b-c14"]?.raw).toBe(editedText);
      expect(sideHost.querySelector(".rs-item-loading")?.textContent ?? null).toBeNull();
      expect(doc.pages.filter((p) => p.id === "pages/org-sink.org").map((p) => p.name)).toEqual(["org-sink"]);
      expect(follow).not.toHaveBeenCalled();
      expect(submit).not.toHaveBeenCalled();
    } finally {
      disposeSide();
      disposePane();
    }
  });
});
