import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "./interface/backend";
import { openTineLink } from "./shell/deepLinkNavigation";
import type { LinkTarget } from "./interface/ipc.gen";
import { installDispatch } from "./actions/dispatch";
import { copyTineLink } from "./actions/blockLinkCopy";
import { pageLink, blockLink } from "./navigation/deepLinks";
import { DeepLinkGraphChoice } from "./shell/navigationViews";
import { ContextMenu } from "./actions/ContextMenu";
import { openPageContextMenu, openContextMenu, closeContextMenu, setSwitcherOpen, switcherOpen, switcherPrefill } from "./ui";
import { resetPageIndex } from "./pageIndex";
import { journalTitle, journalClock, localDayKey } from "./journal";
import { editingId } from "./document/editorController";
import { initParser } from "./text/parse";
import { loadSingle } from "./document/workingSet";
import { isDirty, resetStore, loadedPage } from "./document";
import { bindTestHost } from "./document/host/wiring.test.support";
import { setGraphMeta, bumpGraphEpoch } from "./graphSession";
import { setToasts, toasts } from "./toasts";
import { invalidateBinding } from "./binding";
import { resetPaneLayoutToSingle, splitPane, focusPane, paneRouter } from "./navigation/panes";
import { current as currentRouter } from "./navigation";
import { openMockGraph } from "./backends/mockGraph";
import { graphReads } from "./backends/graphForwards";
const id = "11111111-1111-4111-8111-111111111111";
const root = "/fixture";
const linkTarget = (fields: Partial<LinkTarget> = {}): LinkTarget => ({
  root, displayRoot: "", graphId: null, name: null, pageKind: null, path: null, block: null, error: null, ...fields,
});
const dto = { id: "pages/日本.md", name: "日本", kind: "page" as const, title: "日本", pre_block: null,
  blocks: [{ id, raw: `Linked\nid:: ${id}`, collapsed: false, children: [] }] };
let dispose = () => {};
beforeAll(initParser);
afterEach(() => { dispose(); closeContextMenu(); vi.restoreAllMocks(); delete backend().tineLinks;
  resetStore(); setGraphMeta(null); setToasts([]); document.body.innerHTML = "";
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 }); });
async function setup() {
  // Bound: any edit would reach the page host (`pageSubmit`).
  await bindTestHost();
  setGraphMeta({ root, pages_dir: "pages", journals_dir: "journals", assets_dir: "assets" } as any);
  loadSingle(dto);
  const api = backend();
  api.tineLinks = { identity: vi.fn(async () => id), scanKnownGraphs: vi.fn(async () => [linkTarget({ name: dto.name, pageKind: dto.kind, path: dto.id })]),
    take: vi.fn(async () => []), subscribe: vi.fn(async () => () => {}), handoff: vi.fn(async () => false) };
  vi.spyOn(api, "getPageByPath").mockResolvedValue(dto);
  vi.spyOn(api, "resolveBlocks").mockResolvedValue([{ page: dto.name, kind: dto.kind, blocks: dto.blocks }]);
  const host = document.createElement("div"); document.body.append(host);
  dispose = render(() => <><ContextMenu /><DeepLinkGraphChoice /></>, host);
  return api;
}
describe("GH #181 literal menu and navigation boundaries", () => {
  it("copies a page link from Page actions without changing its content", async () => {
    const api = await setup(); const write = vi.spyOn(api, "writeText").mockResolvedValue();
    const save = vi.spyOn(api, "pageSubmit");
    const before = JSON.stringify(loadedPage(dto.name));
    openPageContextMenu(10, 10, dto.name, "page", true);
    document.querySelector<HTMLButtonElement>('[data-page-action-id="copy-link"]')!.click();
    await vi.waitFor(() => expect(write).toHaveBeenCalledWith(pageLink(dto.name, id)));
    expect(JSON.stringify(loadedPage(dto.name))).toBe(before); expect(save).not.toHaveBeenCalled(); expect(isDirty(dto.name)).toBe(false);
  });
  it("copies an already identified block from its literal menu", async () => {
    const api = await setup(); const write = vi.spyOn(api, "writeText").mockResolvedValue();
    openContextMenu(10, 10, id);
    [...document.querySelectorAll<HTMLElement>(".ctx-item")].find((item) => item.textContent?.trim() === "Copy link")!.click();
    await vi.waitFor(() => expect(write).toHaveBeenCalledWith(blockLink(id)));
  });
  it("navigates an existing external page in the real focused router without saving", async () => {
    const api = await setup(); const save = vi.spyOn(api, "pageSubmit");
    await openTineLink({ kind: "url", url: pageLink(dto.name, id) });
    expect(currentRouter().route()).toMatchObject({ kind: "page", name: dto.name, path: dto.id });
    expect(save).not.toHaveBeenCalled(); expect(isDirty(dto.name)).toBe(false);
  });
  it("opens a block by UUID with a zoom route, never changing collapsed content", async () => {
    const api = await setup(); const save = vi.spyOn(api, "pageSubmit");
    vi.mocked(api.tineLinks!.scanKnownGraphs).mockResolvedValue([linkTarget({ name: dto.name, pageKind: dto.kind, path: dto.id, block: id })]);
    await openTineLink({ kind: "url", url: blockLink(id) });
    expect(currentRouter().route()).toMatchObject({ kind: "page", name: dto.name, block: id });
    expect(save).not.toHaveBeenCalled(); expect(isDirty(dto.name)).toBe(false);
  });
  it("opens in the focused split pane while keeping the other pane's route", async () => {
    await setup();
    const before = paneRouter("main").route();
    const other = splitPane("main", "row")!;
    focusPane(other);
    await openTineLink({ kind: "url", url: pageLink(dto.name, id) });
    expect(paneRouter(other).route()).toMatchObject({ kind: "page", name: dto.name });
    expect(paneRouter("main").route()).toEqual(before);
  });
  it("reports unknown graphs and deleted pages while keeping the current route", async () => {
    const api = await setup(); const before = currentRouter().route();
    vi.mocked(api.tineLinks!.scanKnownGraphs).mockRejectedValueOnce(new Error("Unknown graph"));
    await openTineLink({ kind: "url", url: pageLink("missing", id) });
    expect(currentRouter().route()).toEqual(before); expect(toasts().at(-1)?.message).toContain("Unknown graph");
    vi.mocked(api.getPageByPath).mockResolvedValueOnce(null);
    await openTineLink({ kind: "url", url: pageLink(dto.name, id) });
    expect(currentRouter().route()).toEqual(before); expect(toasts().at(-1)?.message).toContain("no longer exists");
  });
  it("asks which graph copy to use once, then remembers the explicit selection", async () => {
    const api = await setup();
    vi.mocked(api.tineLinks!.scanKnownGraphs).mockResolvedValue([linkTarget({ root: "/copy", graphId: id }), linkTarget({ graphId: id })]);
    let remembered = "";
    vi.spyOn(api, "getAppString").mockImplementation(async () => remembered);
    const remember = vi.spyOn(api, "setAppString").mockImplementation(async (_key, value) => { remembered = value ?? ""; });
    const first = openTineLink({ kind: "url", url: `tine://graph/${id}` });
    await vi.waitFor(() => expect(document.querySelector('[role="dialog"]')).not.toBeNull());
    const uninstall = installDispatch(); // Tab stays in the box
    const buttons = [...document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button')];
    buttons.at(-1)!.focus();
    buttons.at(-1)!.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", bubbles: true, cancelable: true }));
    expect(document.activeElement).toBe(buttons[0]);
    buttons[0].dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", shiftKey: true, bubbles: true, cancelable: true }));
    expect(document.activeElement).toBe(buttons.at(-1));
    uninstall();
    [...document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button')].find((button) => button.textContent === root)!.click();
    await first; expect(remember).toHaveBeenCalledWith(`tine-link-choice:${id}`, root);
    await openTineLink({ kind: "url", url: `tine://graph/${id}` });
    await openTineLink({ kind: "url", url: blockLink(id) });
    expect(document.querySelector('[role="dialog"]')).toBeNull(); expect(remember).toHaveBeenCalledTimes(1);
  });
  it("hands a link to the window that already owns its graph", async () => {
    const api = await setup(); vi.mocked(api.tineLinks!.handoff).mockResolvedValue(true);
    const before = currentRouter().route();
    await openTineLink({ kind: "url", url: pageLink(dto.name, id) });
    expect(currentRouter().route()).toEqual(before); expect(api.getPageByPath).not.toHaveBeenCalled();
  });
  it.each([null, "Graph read failed"])("refuses an unavailable target in the remembered graph copy (%s) instead of using another copy", async (error) => {
    const api = await setup();
    const before = currentRouter().route();
    vi.mocked(api.tineLinks!.scanKnownGraphs).mockResolvedValue([
      linkTarget({ root: "/another-copy", graphId: id, name: dto.name, path: dto.id }),
      linkTarget({ graphId: id, name: dto.name, error }),
    ]);
    vi.spyOn(api, "getAppString").mockResolvedValue(root);
    await openTineLink({ kind: "url", url: pageLink(dto.name, id) });
    expect(currentRouter().route()).toEqual(before);
    expect(api.tineLinks!.handoff).not.toHaveBeenCalled();
    expect(toasts().at(-1)?.message).toContain(error ?? "target not found in the chosen graph copy");
  });
  // A graph switch moves the binding (switchGraph -> resetStore -> invalidateBinding,
  // and loadGraph's new backend binding generation) and repaints (graphEpoch).
  const switchGraph = () => { invalidateBinding(); bumpGraphEpoch(); };
  it("cancels stale identity copies and resolutions after a graph switch", async () => {
    const api = await setup(); const write = vi.spyOn(api, "writeText");
    vi.mocked(api.tineLinks!.identity).mockImplementation(async () => { switchGraph(); return id; });
    await copyTineLink({ page: dto.name }); expect(write).not.toHaveBeenCalled();
    const before = currentRouter().route();
    vi.mocked(api.tineLinks!.scanKnownGraphs).mockImplementation(async () => { switchGraph(); return [linkTarget()]; });
    await openTineLink({ kind: "url", url: pageLink(dto.name, id) }); expect(currentRouter().route()).toEqual(before);
  });
  it("finishes a link copy across a display-only repaint of the same graph (R4)", async () => {
    const api = await setup(); const write = vi.spyOn(api, "writeText");
    vi.mocked(api.tineLinks!.identity).mockImplementation(async () => { bumpGraphEpoch(); return id; });
    await copyTineLink({ page: dto.name });
    expect(write).toHaveBeenCalledWith(pageLink(dto.name, id));
  });
});
describe("current-graph app routes (ADR 0073): quick actions, shortcuts, intents, Spotlight", () => {
  afterEach(() => resetPageIndex());
  const today = () => journalTitle(journalClock.now());
  it("today opens today's journal without writing", async () => {
    const api = await setup(); const save = vi.spyOn(api, "pageSubmit");
    await openTineLink({ kind: "url", url: "tine://today" });
    expect(currentRouter().route()).toMatchObject({ kind: "page", name: today(), pageKind: "journal" });
    expect(save).not.toHaveBeenCalled();
    expect(api.tineLinks!.scanKnownGraphs).not.toHaveBeenCalled();
  });
  it("search opens the switcher with the query", async () => {
    await setup(); setSwitcherOpen(false);
    await openTineLink({ kind: "url", url: "tine://search?q=plan" });
    expect(switcherOpen()).toBe(true);
    expect(switcherPrefill()).toBe("plan");
  });
  it("a graph-less page (Spotlight, Open page intent) opens the existing page of the open graph", async () => {
    const api = await setup();
    const read = vi.spyOn(api, "getPage").mockResolvedValue(dto);
    await openTineLink({ kind: "url", url: `tine://page/${encodeURIComponent(dto.name.toLowerCase())}` });
    expect(currentRouter().route()).toMatchObject({ kind: "page", name: dto.name, path: dto.id });
    // One owner read of the written name, with no kind.
    expect(read.mock.calls).toEqual([[dto.name.toLowerCase()]]);
  });
  it("a graph-less page address opens what the owner opens for the written name", async () => {
    const api = await setup();
    const core = openMockGraph(new Map(Object.entries({
      "logseq/config.edn": '{:journal/page-title-format "yyyy_dd_MM" :journal/file-name-format "yyyy_MM_dd"}\n',
      "journals/2026_11_04.md": "- November 4 body\n",
      "pages/Owner.md": "alias:: Al\n\n- Owner body\n",
    })));
    vi.spyOn(api, "getPage").mockImplementation(graphReads(core.read).getPage);
    // Crossed formats: `2026_04_11` is Nov 4's own title.
    await openTineLink({ kind: "url", url: "tine://page/2026_04_11" });
    expect(currentRouter().route()).toMatchObject({ kind: "page", path: "journals/2026_11_04.md" });
    await openTineLink({ kind: "url", url: "tine://page/al" });
    expect(currentRouter().route()).toMatchObject({ kind: "page", path: "pages/Owner.md" });
    core.current().retire();
  });
  it("a missing page is an error and nothing is created", async () => {
    const api = await setup(); const before = currentRouter().route(); const save = vi.spyOn(api, "pageSubmit");
    vi.spyOn(api, "getPage").mockResolvedValue(null);
    await openTineLink({ kind: "url", url: "tine://page/Gone" });
    expect(currentRouter().route()).toEqual(before);
    expect(save).not.toHaveBeenCalled();
    expect(toasts().at(-1)?.message).toContain("doesn't exist");
  });
  it("capture opens today's journal and starts editing an empty bottom block, writing nothing yet", async () => {
    const api = await setup(); const save = vi.spyOn(api, "pageSubmit");
    const day = localDayKey();
    vi.spyOn(api, "journalDay").mockResolvedValue({ source: null, journal: { day, proposed: false, unreadable: null },
      page: { name: today(), kind: "journal", title: today(), id: "journals/today.md", rev: "r", day, pre_block: null,
        blocks: [{ id: "j1", raw: "first", collapsed: false, children: [] }] } } as any);
    await openTineLink({ kind: "url", url: "tine://capture" });
    expect(currentRouter().route()).toMatchObject({ kind: "page", name: today(), pageKind: "journal" });
    const roots = loadedPage(today())!.roots;
    expect(roots).toHaveLength(2);
    expect(editingId()).toBe(roots[1]);
    expect(save).not.toHaveBeenCalled();
  });
});
