import { fromRow } from "../names";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { rekeyPageIdentityByPath, resetStore, undo, extendFeedForScroll } from "../document";
import { selectBlock, selectedIds, mergeSelection, moveSelection } from "../actions";
import { pageToDto } from "../document/convert";
import { mainPaneRouter, resetTabsToJournals, type PaneRouter } from "../navigation/router";
import { resetPaneLayoutToSingle, setFocusedPaneId, splitPane, paneRouter } from "../navigation/panes";
import { PaneContext } from "../navigation";
import { endEdit, noteSurfaceFocused } from "../document/editorController";
import { installKeybindings, runGlobalCommand } from "../actions/keybindings";
import { applySidebarSession, closeSwitcher, openSwitcher, setRecentPages, setRightSidebar } from "../ui";
import { PageView } from "../render/Page";
import { QuickSwitcher } from "../references/view/QuickSwitcher";
import { SurfaceContext } from "../render/BlockView";
import { RightSidebar } from "../shell/RightSidebar";
import { maybeEditorIn } from "../tests/editorDriver";
import { dispatchFocusedEditorCommand } from "../actions/editorCommandBridge";
import type { PageRead, RefGroup } from "../types";
import { readNow } from "../tests/shownNow.test.support";
import { journalTitle, localDayKey } from "../journal";

const page = (name: string): PageRead => ({
  id: `pages/${name}.md`, name, title: name, kind: "page", pre_block: null,
  blocks: [{ id: `${name}-root`, raw: `${name} visible content`, children: [], collapsed: false },
    { id: `${name}-link`, raw: "[[Other]]", children: [], collapsed: false }],
});
const disposers: (() => void)[] = [];
beforeEach(() => {
  vi.spyOn(backend(), "getPage").mockImplementation(async name => page(name));
  vi.spyOn(backend(), "getPageByPath").mockImplementation(async path => page(path.slice(6, -3)));
  disposers.push(installKeybindings());
  noteSurfaceFocused("main");
});
afterEach(() => {
  for (const dispose of disposers.splice(0).reverse()) dispose();
  closeSwitcher(); setRecentPages([]);
  setRightSidebar([]); applySidebarSession({ rightSidebar: false, rightSidebarItems: [] });
  endEdit("blur"); resetStore(); resetPaneLayoutToSingle(); resetTabsToJournals();
  vi.restoreAllMocks(); document.body.replaceChildren();
  vi.unstubAllGlobals();
});

async function mounted(router: PaneRouter = mainPaneRouter) {
  router.replaceActiveRoute({ kind: "page", name: "Cold", pageKind: "page" });
  const host = document.createElement("div"); document.body.append(host);
  const surface = router.paneId === "main" ? "main" : `pane:${router.paneId}`;
  const dispose = render(() => <PaneContext.Provider value={{ paneId: router.paneId, router }}>
    <SurfaceContext.Provider value={surface}><PageView /></SurfaceContext.Provider>
  </PaneContext.Provider>, host);
  disposers.push(dispose);
  await vi.waitFor(() => expect(document.body.textContent).toContain("Cold visible content"));
  return { host, dispose };
}
function pressDelete() {
  document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true, cancelable: true }));
}

// Port of the cold-selection lane's literal routed-page departure probe.
// Ifods deliberately owns selection by route, including navigation without an outside click.
it("leaving a routed page releases its selection", async () => {
  const { } = await mounted();
  selectBlock("Cold-root");
  expect(selectedIds()).toEqual(["Cold-root"]);
  mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Other", pageKind: "page" });
  await vi.waitFor(() => expect(document.body.textContent).toContain("Other visible content"));
  expect(document.body.textContent).not.toContain("Cold visible content");
  expect(selectedIds()).toEqual([]);
});

it.each(["link", "palette", "back", "forward", "keyboard"])("Delete after %s navigation leaves the departed page unchanged", async entry => {
  const { host } = await mounted();
  if (entry === "back") mainPaneRouter.openPageTarget(fromRow({ name: "Other", pageKind: "page" }), { inPlace: true });
  if (entry === "forward") {
    mainPaneRouter.openPageTarget(fromRow({ name: "Other", pageKind: "page" }), { inPlace: true });
    mainPaneRouter.goBack();
  }
  const source = entry === "back" ? "Other" : "Cold";
  await vi.waitFor(() => expect(document.body.textContent).toContain(`${source} visible content`));
  selectBlock(`${source}-root`);
  const before = pageToDto(source);
  if (entry === "link") host.querySelector<HTMLAnchorElement>("a.page-ref")!.click();
  if (entry === "palette") {
    const paletteHost = document.createElement("div"); document.body.append(paletteHost);
    disposers.push(render(() => <QuickSwitcher />, paletteHost));
    setRecentPages([{ name: "Other", kind: "page", path: "pages/Other.md" }]);
    openSwitcher({ mode: "pages" });
    const row = await vi.waitFor(() => {
      const row = [...document.querySelectorAll<HTMLElement>(".switcher-row")].find(row => row.textContent?.includes("Other"));
      expect(row).toBeDefined(); return row!;
    });
    row.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
  }
  if (entry === "back") mainPaneRouter.goBack();
  if (entry === "forward") mainPaneRouter.goForward();
  if (entry === "keyboard") runGlobalCommand("go/journals");
  await vi.waitFor(() => expect(document.body.textContent).not.toContain(`${source} visible content`));
  pressDelete();
  expect(pageToDto(source)).toEqual(before);
  expect(selectedIds()).toEqual([]);
  undo();
  expect(pageToDto(source)).toEqual(before);
});

it("retiring another pane preserves selection, while the selected right pane's route retires it", async () => {
  const right = splitPane("main", "row")!;
  const leftView = await mounted();
  const rightRouter = paneRouter(right);
  const rightView = await mounted(rightRouter);
  setFocusedPaneId(right); noteSurfaceFocused(`pane:${right}`);
  selectBlock("Cold-root");
  mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Other", pageKind: "page" });
  await vi.waitFor(() => expect(leftView.host.textContent).toContain("Other visible content"));
  expect(selectedIds()).toEqual(["Cold-root"]);
  leftView.dispose();
  expect(selectedIds()).toEqual(["Cold-root"]);
  const before = pageToDto("Cold");
  rightRouter.replaceActiveRoute({ kind: "page", name: "Other", pageKind: "page" });
  await vi.waitFor(() => expect(rightView.host.textContent).toContain("Other visible content"));
  pressDelete();
  expect(pageToDto("Cold")).toEqual(before);
  expect(selectedIds()).toEqual([]);
});

it("unmounting the selected surface retires selection", async () => {
  const { dispose } = await mounted();
  selectBlock("Cold-root");
  const before = pageToDto("Cold");
  dispose(); pressDelete();
  expect(pageToDto("Cold")).toEqual(before);
  expect(selectedIds()).toEqual([]);
});

it("a sidebar selection survives main-pane navigation and retires when its own card closes", async () => {
  const { } = await mounted();
  applySidebarSession({ rightSidebar: true, rightSidebarItems: [{ kind: "page", name: "Cold", pageKind: "page" }] });
  const sidebar = document.createElement("div"); document.body.append(sidebar);
  disposers.push(render(() => <RightSidebar />, sidebar));
  await vi.waitFor(() => expect(sidebar.textContent).toContain("Cold visible content"));
  const surface = sidebar.querySelector<HTMLElement>("[data-sidebar-surface]")!.dataset.sidebarSurface!;
  noteSurfaceFocused(surface); selectBlock("Cold-root");
  mainPaneRouter.openPageTarget(fromRow({ name: "Other", pageKind: "page" }));
  await vi.waitFor(() => expect(document.body.textContent).toContain("Other visible content"));
  expect(selectedIds()).toEqual(["Cold-root"]);
  const before = pageToDto("Cold");
  setRightSidebar([]); pressDelete();
  expect(selectedIds()).toEqual([]);
  expect(pageToDto("Cold")).toEqual(before);
});

const command = (key: string) => document.body.dispatchEvent(new KeyboardEvent("keydown",
  { key, ctrlKey: key === "x", bubbles: true, cancelable: true }));
/** Two sidebar cards, Cold and Other; Escape selects a block of the first, or of a reference group in it. */
async function selectedInCard(where: "body" | "reference") {
  const source = page("Source");
  vi.spyOn(backend(), "getBacklinks").mockImplementation(async name => ({ rev: "0", answer: name === "Cold"
    ? [{ page: "Source", kind: "page", path: source.id, blocks: [source.blocks[0]], ...readNow() } as RefGroup] : [] }));
  mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Other", pageKind: "page" });
  applySidebarSession({ rightSidebar: true, rightSidebarItems: ["Cold", "Other"].map(name => ({ kind: "page", name, pageKind: "page" })) });
  const sidebar = document.createElement("div"); document.body.append(sidebar);
  disposers.push(render(() => <RightSidebar />, sidebar));
  const owner = where === "body" ? "Cold" : "Source", id = `${owner}-root`;
  const select = async () => {
    const row = () => sidebar.querySelector<HTMLElement>(`.rs-item [data-block-id="${id}"]`);
    const content = await vi.waitFor(() => {
      const content = row()?.querySelector<HTMLElement>(".block-content");
      expect(content).toBeTruthy(); return content!;
    });
    content.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
    document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
    const editor = await vi.waitFor(() => {
      const editor = maybeEditorIn(sidebar, id); expect(editor).not.toBeNull(); return editor!;
    });
    editor.keydown({ key: "Escape", code: "Escape" });
    expect(selectedIds()).toEqual([id]);
  };
  await select();
  return { sidebar, owner, select };
}
const press = (root: ParentNode, selector: string, at = 0) => root.querySelectorAll<HTMLElement>(selector)[at].click();
const cardMenu = (sidebar: HTMLElement, action: string) => {
  press(sidebar, "[data-right-sidebar-item-actions]", 1);
  press(document, `[data-right-sidebar-item-action="${action}"]`);
};
const allMenu = (sidebar: HTMLElement, action: string) => {
  press(sidebar, "[data-right-sidebar-actions]");
  press(document, `[data-right-sidebar-action="${action}"]`);
};
const leaveCard: Record<string, (sidebar: HTMLElement) => void> = {
  "its fold button": sidebar => press(sidebar, "[data-right-sidebar-item-toggle]"),
  "Collapse all": sidebar => allMenu(sidebar, "collapse-all"),
  "Collapse others": sidebar => cardMenu(sidebar, "collapse-others"),
  "its close button": sidebar => press(sidebar, ".rs-item .rs-close"),
  "Close others": sidebar => cardMenu(sidebar, "close-others"),
  "Close all": sidebar => allMenu(sidebar, "close-all"),
};
it.each(Object.keys(leaveCard).flatMap(way => (["body", "reference"] as const).flatMap(where =>
  ["Delete", "x"].map(key => [way, where, key] as const))),
)("%s ends a selection in the card's %s: %s takes nothing out of sight", async (way, where, key) => {
  const { sidebar, owner } = await selectedInCard(where);
  const before = pageToDto(owner);
  leaveCard[way](sidebar);
  expect(sidebar.querySelector(`[data-block-id="${owner}-root"]`)).toBeNull();
  expect(selectedIds()).toEqual([]);
  command(key);
  await new Promise(resolve => setTimeout(resolve));
  expect(pageToDto(owner)).toEqual(before);
});

it("a card folded and opened again ends its next selection when it is folded once more", async () => {
  const { sidebar, select } = await selectedInCard("body");
  const fold = leaveCard["its fold button"];
  fold(sidebar); fold(sidebar);
  expect(selectedIds()).toEqual([]);
  await select();
  fold(sidebar);
  expect(selectedIds()).toEqual([]);
});

it.each(["Delete", "x"])("a rename of the page keeps the selection in its open card, and %s takes the block", async key => {
  const { sidebar } = await selectedInCard("body");
  expect(rekeyPageIdentityByPath("pages/Cold.md", "Fresh")).toBe(true);
  await vi.waitFor(() => expect(sidebar.querySelector(".rs-item-title")?.textContent).toBe("Fresh"));
  expect(selectedIds()).toEqual(["Cold-root"]);
  command(key);
  await vi.waitFor(() => expect(pageToDto("Fresh")!.blocks.map(block => block.id)).toEqual(["Cold-link"]));
});

it("navigation retires selection made by Escape inside a nested editable page embed", async () => {
  vi.mocked(backend().getPage).mockImplementation(async name => name === "Cold"
    ? { ...page(name), blocks: [...page(name).blocks, { id: "embed", raw: "{{embed [[Source]]}}", children: [], collapsed: false }] }
    : page(name));
  const { host } = await mounted();
  const content = await vi.waitFor(() => {
    const content = host.querySelector<HTMLElement>('.embed-block [data-block-id="Source-root"] > .block-main .block-content');
    expect(content).not.toBeNull(); return content!;
  });
  content.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
  document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
  const editor = await vi.waitFor(() => {
    const editor = maybeEditorIn(host, "Source-root"); expect(editor).not.toBeNull(); return editor!;
  });
  editor.keydown({ key: "Escape", code: "Escape" });
  expect(selectedIds()).toEqual(["Source-root"]);
  const before = pageToDto("Source");
  mainPaneRouter.openPageTarget(fromRow({ name: "Other", pageKind: "page" }));
  await vi.waitFor(() => expect(document.body.textContent).toContain("Other visible content"));
  pressDelete();
  expect(selectedIds()).toEqual([]);
  expect(pageToDto("Source")).toEqual(before);
});

// Merge review F1 (delete) and round 2 (merge): the owner's own reselection after deleting a
// selected embed host, and after merging, keeps the selection's surface, not the unmounted
// inner editor's, so navigation still retires it and a later Delete cannot reach the departed page.
it.each(["delete", "merge"])("the block reselected after %s is still retired by navigation", async after => {
  vi.mocked(backend().getPage).mockImplementation(async name => name === "Cold"
    ? { ...page(name), blocks: [...page(name).blocks, { id: "embed", raw: "{{embed [[Source]]}}", children: [], collapsed: false }] }
    : page(name));
  const { host } = await mounted();
  const content = await vi.waitFor(() => {
    const content = host.querySelector<HTMLElement>('.embed-block [data-block-id="Source-root"] > .block-main .block-content');
    expect(content).not.toBeNull(); return content!;
  });
  content.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
  document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button: 0 }));
  await vi.waitFor(() => expect(maybeEditorIn(host, "Source-root")).not.toBeNull());
  expect(dispatchFocusedEditorCommand("editor/select-embedding-block")).toBe(true);
  expect(selectedIds()).toEqual(["embed"]);
  pressDelete();
  expect(selectedIds()).toEqual(["Cold-link"]);
  if (after === "merge") {
    moveSelection(-1, true);
    expect(selectedIds()).toEqual(["Cold-root", "Cold-link"]);
    expect(mergeSelection()).toBe(true);
    expect(selectedIds()).toEqual(["Cold-root"]);
  }
  const before = pageToDto("Cold");
  mainPaneRouter.openPageTarget(fromRow({ name: "Other", pageKind: "page" }));
  await vi.waitFor(() => expect(document.body.textContent).toContain("Other visible content"));
  pressDelete();
  expect(selectedIds()).toEqual([]);
  expect(pageToDto("Cold")).toEqual(before);
});

it("paging and scrolling to another journal day preserves the still-visible selection", async () => {
  vi.stubGlobal("IntersectionObserver", class { observe() {} unobserve() {} disconnect() {} });
  const journal = (offset: number): PageRead => {
    const date = new Date(); date.setDate(date.getDate() - offset);
    return { ...page(journalTitle(date)), kind: "journal" };
  };
  const today = journal(0), yesterday = journal(1), older = journal(2);
  vi.spyOn(backend(), "journalFeedPage").mockImplementation(async (_limit, before) => ({
    upcoming: [], pages: before == null ? [today, yesterday] : [older], view_rev: "1", as_of_day: localDayKey(),
    done: before != null, next_before_day: before == null ? localDayKey() - 2 : null,
  }));
  mainPaneRouter.resetTabsToJournals();
  const host = document.createElement("div"); document.body.append(host);
  disposers.push(render(() => <PageView />, host));
  await vi.waitFor(() => expect(document.body.textContent).toContain(`${today.name} visible content`));
  selectBlock(`${today.name}-root`);
  await extendFeedForScroll();
  host.dispatchEvent(new Event("scroll"));
  await vi.waitFor(() => expect(document.body.textContent).toContain(`${older.name} visible content`));
  expect(document.body.textContent).toContain(`${today.name} visible content`);
  expect(selectedIds()).toEqual([`${today.name}-root`]);
  vi.unstubAllGlobals();
});
