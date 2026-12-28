import { useEditorKind } from "./tests/editorKind";
import { openConfiguredHomePage, openHomeBackground } from "./navigation/homePage";
import { closePane, focusPane } from "./navigation";
import { fromFile, fromRow } from "./names";
import type { PageKind } from "./types";
import { openBlockInSidebar, openSidebarTarget, moveRightSidebarItem, setAllRightSidebarItemsCollapsed, captureHistorySidebarContext, restoreHistorySidebarContext, setRightSidebarItemCollapsed, openWrittenSidebar } from "./ui";
import { openInPageFind, closeInPageFind, setInPageFindQuery, inPageFindMatches } from "./inpageFind";

import { setActiveLocale } from "./i18n";
import { openJournalDay } from "./navigation/journalsNavigation";
import { InlineText, PageRef } from "./render/inline";
import { deletePage, emptyPage, pinPageNearViewport, pinPageWhileDrafting } from "./document";
import { invalidatePageRead } from "./document/readAdmission";
import { routeTitle } from "./navigation/router";
import { splitPane, paneRouter, layoutPaneIds } from "./navigation/panes";
import { buildPersistedSession, parsePersistedSession } from "./navigation/session";
import { describe, afterEach, beforeEach, expect, it, vi } from "vitest";
import { createRoot } from "solid-js";
import { render } from "solid-js/web";
import { AllPages } from "./references/view/AllPages";
import { QuickSwitcher } from "./references/view/QuickSwitcher";
import { PaneTree } from "./App";
import { backend } from "./interface/backend";
import { invalidateBinding } from "./binding";
import { RightSidebar } from "./shell/RightSidebar";
import { Sidebar } from "./shell/Sidebar";
import { bindHost, flushPage, loadRoutedPage, node, loadedPage, resetStore, setRaw } from "./document";
import { forgetPage } from "./document/workingSet";
import { applyConfigDerivedState } from "./graph";
import { graphIdentity, graphReads, graphStoreReads } from "./backends/graphForwards";
import { graphMeta, setGraphMeta } from "./graphSession";
import { openMockGraph } from "./backends/mockGraph";
import { mockPageHost } from "./backends/mockPageHost";
import { applyNameDelta, installNameIndex, resolveName } from "./nameIndex";
import { current, layoutRoot, resetPaneLayoutToSingle } from "./navigation";
import { refreshPageIndex, resetPageIndex } from "./pageIndex";
import { ContextMenu } from "./actions/ContextMenu";
import { EmbedMacro } from "./render/EmbedMacro";
import { NameIndex, __tineReinstantiate, parse_block_json } from "./interface/wasm/lsdoc_wasm";
import { writtenProposal } from "./document";
import { editorIn, maybeEditorIn } from "./tests/editorDriver";
import { pointerClick } from "./tests/openingClickCases";
import { favoritesAfter } from "./favorites.test.support";
import { rightSidebar, closeRightSidebarItem, sidebarSession, recentPages, setRecentPages, applySidebarSession, contextMenu, favorites, isFavorite, resetLeftSidebarSections, seedFavorites, setContextMenu, toggleFavorite, closeSwitcher, openSwitcher } from "./ui";

const journal = "journals/2026_11_04.md";
const title = "Nov 4th, 2026";
const config = "logseq/config.edn";
let receive: Parameters<ReturnType<typeof backend>["onPageMail"]>[0];
const cleanup: Array<() => void> = [];
const settle = async () => {
  for (let i = 0; i < 3; i++) await new Promise<void>(resolve => setImmediate(resolve));
};

beforeEach(() => {
  const Encoder = TextEncoder;
  vi.stubGlobal("TextEncoder", class extends Encoder {
    encode(value?: string) { return Uint8Array.from(super.encode(value)); }
  });
  resetStore();
  resetPageIndex();
  resetLeftSidebarSections();
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", pageKind: "page", name: "Start", path: "pages/Start.md" }],
    pos: 0, pinned: false }], activeIndex: 0 });
});

afterEach(async () => {
  while (cleanup.length) cleanup.pop()!();
  setContextMenu(null);
  applySidebarSession({ rightSidebar: false, rightSidebarItems: [] });
  resetStore();
  setGraphMeta(null);
  await settle();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

/** config.edn's list after each change the window sent. */
const listsAfter = (saved: { mock: { results: { value: unknown }[] } }) => Promise.all(saved.mock.results.map(({ value }) => value as Promise<string[]>));

async function fixture(text: string, options: { absent?: boolean; crossed?: boolean; cold?: boolean; noApril?: boolean; extra?: [string, string][] } = {}) {
  const api = backend();
  const names = [text, "Keep Spelling"];
  const settings = options.crossed ? ':journal/page-title-format "yyyy_dd_MM" :journal/file-name-format "yyyy_MM_dd"' : "";
  const original = `{:favorites ${JSON.stringify(names)} ${settings}}\n`;
  const files = new Map([
    [config, original], ["pages/Start.md", "- Start body"], ["pages/Foo.md", "- Old body"],
    ["pages/Owner.md", "alias:: Al, Briefing, [[2026-11-07]]\n\n- Owner body"], ["journals/Briefing.md", "- Briefing body"],
  ]);
  if (!options.absent) files.set(journal, "alias:: Journal Alias\n\n- Journal body");
  if (options.crossed && !options.noApril) files.set("journals/2026_04_11.md", "- April body");
  for (const [path, body] of options.extra ?? []) files.set(path, body);
  const disk = openMockGraph(files);
  const host = mockPageHost(disk, () => "Refused");
  const stop = await host.onPageMail(mail => receive(mail));
  cleanup.push(() => { stop(); disk.current().retire(); });
  for (const [key, fn] of Object.entries({ ...graphReads(disk.read), ...graphStoreReads(disk.read) })) {
    vi.spyOn(api as any, key).mockImplementation(fn as never);
  }
  for (const key of ["pageWindowReloaded", "pageOpen", "pageSubmit", "pageMove", "pageDiscard",
    "pageClose", "pageDelete", "pageDeleteFile", "pageWait", "pageSaveNow", "pageOwed", "pageUnsaved"] as const) {
    vi.spyOn(api, key).mockImplementation(host[key] as never);
  }
  vi.spyOn(api, "onPageMail").mockImplementation(async cb => { receive = cb; return () => {}; });
  vi.spyOn(api, "graphBindingGeneration").mockReturnValue(1);
  vi.spyOn(api, "saveSession").mockResolvedValue();
  vi.spyOn(api, "setAppString").mockResolvedValue();
  let listed = names;
  const saved = vi.spyOn(api, "changeFavorites").mockImplementation(async (change) => (listed = favoritesAfter(listed, change)));
  const follow = vi.spyOn(api, "followPageIdentity");
  const { meta } = await graphIdentity(disk.read);
  applyConfigDerivedState({ ...meta, root: "/test" }, null);
  await bindHost();
  await refreshPageIndex();
  if (!options.cold) cleanup.push(createRoot(dispose => { installNameIndex(); return dispose; }));
  seedFavorites(names, null);
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <><Sidebar /><PaneTree node={layoutRoot()} path={[]} /><RightSidebar /><ContextMenu /></>, root);
  cleanup.push(() => { dispose(); root.remove(); });
  await settle();
  const row = root.querySelector<HTMLElement>("#sidebar-favorites-list .nav-page")!;
  expect(row.textContent).toContain(text);
  return { api, root, row, files, disk, saved, follow, original };
}

async function embed(text: string) {
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <EmbedMacro body={`[[${text}]]`} />, root);
  cleanup.push(() => { dispose(); root.remove(); });
  await settle();
  return root;
}

async function edit(root: Element, body: string, path: string, api: ReturnType<typeof backend>) {
  expect(root.textContent).toContain(body);
  const block = [...root.querySelectorAll<HTMLElement>("[data-block-id]")].find(el => el.textContent?.includes(body))!;
  const id = block.dataset.blockId!;
  const page = node(id)!.page;
  expect(loadedPage(page)?.id).toBe(path);
  pointerClick(block.querySelector(".block-content")!);
  const editor = await vi.waitFor(() => editorIn(root, id));
  editor.input("Edited here", undefined, { inputType: "insertText", data: "Edited here" });
  editor.keydown({ key: "Escape", bubbles: true, cancelable: true });
  await vi.waitFor(() => expect(node(id)?.raw).toBe("Edited here"));
  expect(await flushPage(page)).toBe(true);
  expect((await api.getPageByPath(path))?.blocks[0].raw).toBe("Edited here");
}

it("names one thing by its file, else its day, else its folded name, through Wasm", async () => {
  const { api } = await fixture("Foo");
  const index = new NameIndex(1n);
  cleanup.push(() => index.free());
  expect(index.identity("Foo")).toBeUndefined();
  expect(index.load(await api.nameSnapshot!())).toBe(1);
  for (const text of ["Journal Alias", "2026-11-04", title]) expect(index.identity(text)).toBe(`file:${journal}`);
  expect(index.identity("Briefing")).toBe("file:journals/Briefing.md");
  expect(index.identity("2026-11-07")).toBe("file:pages/Owner.md");
  expect(index.identity("2026-11-08")).toBe("day:20261108");
  expect(index.identity(" MISSING ")).toBe("page:missing");
  expect(writtenProposal((await api.writtenProposal("2026-11-08"))!)).toMatchObject({ day: 20261108, path: "journals/2026_11_08.md", proposed: true });
  expect(writtenProposal((await api.writtenProposal("Missing"))!)).toEqual({ name: "Missing", pageKind: "page" });
});

it("answers names again after the parser restarted, and never throws meanwhile", async () => {
  await fixture("Foo");
  for (const restarts of [1, 2]) {
    for (let i = 0; i < restarts; i++) __tineReinstantiate();
    expect(isFavorite("Elsewhere")).toBeUndefined();
    expect(resolveName("Foo", "page")).toEqual({ kind: "unknown" });
    await settle();
    expect(resolveName("Foo", "page")).toMatchObject({ id: "pages/Foo.md" });
    expect([isFavorite("Foo"), isFavorite("Elsewhere")]).toEqual([true, false]);
  }
});

it.each(["star", "menu"])("a favorite's %s pressed right after the parser restarted writes nothing, and then takes it away", async control => {
  const { root, saved } = await fixture("Al");
  current().openPageTarget(fromFile("pages/Owner.md", "Owner", "page"));
  await vi.waitFor(() => expect(root.querySelector(".fav-star.active")).not.toBeNull());
  const press = async (then = () => {}) => {
    if (control === "menu") { setContextMenu({ x: 1, y: 1, kind: "page", name: "Owner", pageKind: "page" } as never); await settle(); }
    then();
    (control === "star" ? root : document).querySelector<HTMLElement>(control === "star" ? ".fav-star" : '[data-page-action-id="favorite-toggle"]')!.click();
    await settle();
  };
  await press(__tineReinstantiate);
  expect(saved).not.toHaveBeenCalled();
  await press();
  expect(await listsAfter(saved)).toEqual([["Keep Spelling"]]);
});

it("Find on a page with a block the parser refuses finds the others, and the star and the names still answer", async () => {
  const { root } = await fixture("Al", { extra: [["pages/Owner.md", "alias:: Al\n\n- needle one\n- middle\n- needle two"]] });
  current().openPageTarget(fromFile("pages/Owner.md", "Owner", "page"));
  await vi.waitFor(() => expect(root.querySelector(".fav-star.active")).not.toBeNull());
  // A block the parser refuses, as typing or a paste can leave one.
  setRaw(loadedPage("Owner")!.roots.find(id => node(id)!.raw === "middle")!, `${"> ".repeat(1100)}end`);
  await settle();
  resolveName("Foo", "page"); // the block's drawing restarted the parser: the first question makes the names again
  await settle();
  expect(resolveName("Foo", "page")).toMatchObject({ id: "pages/Foo.md" });
  cleanup.push(() => { setInPageFindQuery(""); closeInPageFind({ restoreFocus: false }); });
  openInPageFind();
  setInPageFindQuery("needle");
  expect(inPageFindMatches().map(match => node(match.blockId)?.raw)).toEqual(["needle one", "needle two"]);
  // The block's drawing was refused already, so Find does not give it to the parser again: the names answer at once.
  expect(resolveName("Foo", "page")).toMatchObject({ id: "pages/Foo.md" });
  expect([isFavorite("Al"), isFavorite("Elsewhere")]).toEqual([true, false]);
  expect(root.querySelector(".fav-star.active")).not.toBeNull();
  // Find again: the same.
  closeInPageFind({ restoreFocus: false });
  openInPageFind();
  setInPageFindQuery("needle");
  expect(inPageFindMatches()).toHaveLength(2);
  expect(resolveName("Foo", "page")).toMatchObject({ id: "pages/Foo.md" });
});

it("Find keeps names and favorites working after more than 20 different texts that stop the parser", async () => {
  const { root } = await fixture("Al", { extra: [["pages/Owner.md", "alias:: Al\n\n- needle one\n- value\n- block"]] });
  current().openPageTarget(fromFile("pages/Owner.md", "Owner", "page"));
  await vi.waitFor(() => expect(root.querySelector(".fav-star.active")).not.toBeNull());
  const [, value, block] = loadedPage("Owner")!.roots;
  cleanup.push(() => { setInPageFindQuery(""); closeInPageFind({ restoreFocus: false }); });
  for (let i = 0; i < 25; i++) {
    // A hidden property whose value alone stops the parser, and a block that does.
    setRaw(value, `needle value\ntine.note:: ${"> ".repeat(1100)}end ${i}`);
    setRaw(block, `${"> ".repeat(1100)}needle ${i}`);
    openInPageFind();
    setInPageFindQuery("needle");
    expect(inPageFindMatches()).toHaveLength(3);
    closeInPageFind({ restoreFocus: false });
    resolveName("Foo", "page"); // the first question after a restart makes the names again
    await settle();
    expect(resolveName("Foo", "page"), `text ${i}`).toMatchObject({ id: "pages/Foo.md" });
  }
  expect([isFavorite("Al"), isFavorite("Elsewhere")]).toEqual([true, false]);
  expect(root.querySelector(".fav-star.active")).not.toBeNull();
});

it("stops making the names again when the same text keeps stopping the parser", async () => {
  await fixture("Foo");
  const same = `${"> ".repeat(1100)}same`;
  let answered = 0;
  for (let i = 0; i < 25; i++) {
    expect(() => parse_block_json(same, false)).toThrow();
    resolveName("Foo", "page");
    await settle();
    if (resolveName("Foo", "page").kind !== "unknown") answered++;
  }
  expect(answered).toBe(21); // the first stop is a new text's; 20 more are allowed
});

it("drops a click when the window changes graph before the answer", async () => {
  const { api, row } = await fixture("Foo");
  const before = current().route();
  row.click();
  expect(api.getPage).toHaveBeenCalledWith("Foo");
  invalidateBinding();
  await settle();
  expect(current().route()).toEqual(before);
});

it("asks the host before the window has claims, even with crossed dates", async () => {
  const { row } = await fixture("2026_04_11", { crossed: true, cold: true });
  expect(resolveName("2026_04_11", "journal")).toEqual({ kind: "unknown" });
  row.click();
  await settle();
  expect(current().route()).toMatchObject({ path: journal });
});

it.each([false, true])("opens and edits the moved Favorite with delayed claims, path reused %s", async reuse => {
  const { api, files, disk, root, row, saved, follow, original } = await fixture("Foo");
  expect(resolveName("Foo", "page")).toMatchObject({ id: "pages/Foo.md" });
  // Another window has published the move. This window still holds the old claims.
  await disk.current().write("pages/Moved.md", "title:: Foo\n\n- REAL BODY");
  await disk.current().write("pages/Foo.md", reuse ? "title:: Bar\n\n- OTHER BODY" : null);
  expect(resolveName("Foo", "page")).toMatchObject({ id: "pages/Foo.md" });
  row.click();
  await settle();
  expect(current().route()).toMatchObject({ name: "Foo", path: "pages/Moved.md" });
  expect(root.textContent).not.toContain("OTHER BODY");
  await edit(root, "REAL BODY", "pages/Moved.md", api);
  const { binding, sequence } = JSON.parse(await api.nameSnapshot!());
  applyNameDelta(JSON.stringify({ binding, from: sequence - 1, to: sequence, edits: null }));
  await settle();
  expect(resolveName("Foo", "page")).toMatchObject({ id: "pages/Moved.md" });
  expect(current().route()).toMatchObject({ path: "pages/Moved.md" });
  expect(follow).not.toHaveBeenCalled();
  expect(saved).not.toHaveBeenCalled();
  expect(files.get(config)).toBe(original);
});

it.each([false, true])("admits the new spelling after Al disappears, fresh claims %s", async fresh => {
  const { disk, row, api, saved, follow } = await fixture("Al");
  await disk.current().write("pages/Owner.md", "- Owner body");
  if (fresh) {
    const { binding, sequence } = JSON.parse(await api.nameSnapshot!());
    applyNameDelta(JSON.stringify({ binding, from: sequence - 1, to: sequence, edits: null }));
    await settle();
    expect(resolveName("Al", "page").kind).toBe("absent");
  }
  row.click();
  await settle();
  expect(api.getPage).toHaveBeenCalledWith("Al");
  expect(current().route()).toMatchObject({ name: "Al" });
  expect(saved).not.toHaveBeenCalled();
  expect(follow).not.toHaveBeenCalled();
});

it.each([[title, true], ["2026-11-04", true], ["Foo", false], [title, false]] as const)(
  "Shift-click admits %s to the sidebar, absent %s", async (text, absent) => {
    const { row, root } = await fixture(text, { absent });
    row.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: true }));
    await settle();
    expect(root.querySelector(".rs-item-body:not(.rs-item-loading)")).toBeTruthy();
  });

it.each([["Journal Alias", false], ["2026_11_04", false], ["2026-11-04", false], ["2026-11-04", true], ["Al", false]] as const)(
  "removes exactly the menu subject for %s, absent %s", async (text, absent) => {
    const { row, saved } = await fixture(text, { absent });
    row.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, button: 2 }));
    await settle();
    const menu = contextMenu();
    if (menu?.kind !== "page") throw Error("Missing page menu");
    expect(menu.name).toBe(text === "Al" ? "Owner" : text);
    expect(isFavorite(menu.name)).toBe(true);
    document.querySelector<HTMLElement>('[data-page-action-id="favorite-toggle"]')!.click();
    await settle();
    expect(await listsAfter(saved)).toEqual([["Keep Spelling"]]);
    toggleFavorite(text);
    await settle();
    expect((await listsAfter(saved))[1]).toEqual(["Keep Spelling", text]);
  });

it.each([["Journal Alias", title], ["2026-11-04", title], ["Al", "Owner"], ["2026-11-07", "Owner"]] as const)(
  "the star of the page a Favorite %s opens is on, and takes every such Favorite away", async (text, page) => {
    const { saved } = await fixture(text);
    toggleFavorite("Foo");
    expect(isFavorite(page)).toBe(true);
    toggleFavorite(page);
    await settle();
    expect(isFavorite(page)).toBe(false);
    expect((await listsAfter(saved)).at(-1)).toEqual(["Keep Spelling", "Foo"]);
  });

it.each([["2026_11_04", title], ["2026-11-04", title], ["2026-11-08", "Nov 8th, 2026"], ["foo", "Foo"]] as const)(
  "before the names have arrived the star of %s is on for %s, and one click takes it off", async (text, page) => {
    const { saved } = await fixture(text, { cold: true });
    expect(isFavorite(page)).toBe(true);
    toggleFavorite(page);
    await settle();
    expect((await listsAfter(saved)).at(-1)).toEqual(["Keep Spelling"]);
  });

it("the star and the menu take no click until the names tell that the page is a favorite under its alias", async () => {
  const { root, saved } = await fixture("Al", { cold: true });
  current().openPageTarget(fromFile("pages/Owner.md", "Owner", "page"));
  await vi.waitFor(() => expect(root.querySelector(".fav-star")).not.toBeNull());
  const star = () => root.querySelector<HTMLButtonElement>(".fav-star")!;
  const item = async () => {
    setContextMenu({ x: 1, y: 1, kind: "page", name: "Owner", pageKind: "page" } as never); await settle();
    return [...document.querySelectorAll<HTMLButtonElement>(".ctx-item")].find(el => /favorites/i.test(el.textContent!))!;
  };
  star().click();
  expect(await item()).toBeUndefined();
  setContextMenu(null as never);
  expect(favorites().map(f => f.name)).toEqual(["Al", "Keep Spelling"]);
  cleanup.push(createRoot(dispose => { installNameIndex(); return dispose; }));
  await settle();
  expect(star().classList.contains("active")).toBe(true);
  expect((await item()).textContent).toMatch(/remove/i);
  setContextMenu(null as never);
  star().click(); await settle();
  expect(favorites().map(f => f.name)).toEqual(["Keep Spelling"]);
  expect(saved).toHaveBeenCalledTimes(1);
});

describe("a sidebar row is marked while its page is shown", () => {
  const marked = (root: Element) => [...root.querySelectorAll<HTMLElement>("#sidebar-favorites-list .nav-page.active, #sidebar-recent-list .nav-page.active")]
    .map(row => row.textContent!.trim().replace(/^⭐\s*/, ""));
  const show = async (path: string, name: string, kind: PageKind, block?: string) => {
    current().openPageTarget(fromFile(path as `${string}.md`, name, kind, block));
    await settle();
  };
  it.each([["Al", false], ["Foo", false], [title, false], ["Journal Alias", false], ["Missing", false], ["Nov 8th, 2026", false], [title, true]] as const)(
    "a Favorite %s, absent %s, opened from its row", async (text, absent) => {
      const { root, row } = await fixture(text, { absent });
      setRecentPages([]);
      pointerClick(row);
      await vi.waitFor(() => expect(current().route()).toMatchObject({ kind: "page" }));
      await vi.waitFor(() => expect(recentPages()).toHaveLength(1));
      await settle();
      expect(marked(root)).toEqual([text, recentPages()[0].name]);
    });
  it("stays while the page is zoomed", async () => {
    const { root, api } = await fixture("Al");
    const block = (await api.getPageByPath("pages/Owner.md"))!.blocks[0].id;
    await show("pages/Owner.md", "Owner", "page", block);
    expect(current().route()).toMatchObject({ block });
    setRecentPages([]);
    expect(marked(root)).toEqual(["Al"]);
  });
  it("is the recent row of the shown file, and of the shown kind", async () => {
    const extra: [string, string][] = [["pages/Twin.md", "- Page body"], ["journals/Twin.md", "- Journal body"]];
    const { root } = await fixture("Twin", { extra });
    setRecentPages([{ name: "Twin", kind: "page", path: "pages/Twin.md" }]);
    await show("pages/Twin.md", "Twin", "page");
    expect([...root.querySelectorAll("#sidebar-recent-list .active")]).toHaveLength(1);
    expect([...root.querySelectorAll("#sidebar-favorites-list .active")]).toHaveLength(0);
    await show("journals/Twin.md", "Twin", "journal");
    expect([...root.querySelectorAll("#sidebar-favorites-list .active")]).toHaveLength(1);
  });
});

// The names of a delete reach the window after the delete's own answer or before it, there with the page list or ahead of it;
// or the window holds no names yet.
describe.each(["after", "before", "alone before", "never before or after"] as const)("a delete whose names arrive %s its answer", order => {
  async function remove(text: string, page: string, kind: PageKind, path: string, extra: [string, string][]) {
    const { api, disk } = await fixture(text, { extra, cold: order === "never before or after" });
    const publish = async () => {
      if (order !== "alone before") await refreshPageIndex();
      const { binding, sequence } = JSON.parse(await api.nameSnapshot!());
      applyNameDelta(JSON.stringify({ binding, from: sequence - 1, to: sequence, edits: null }));
      await settle();
    };
    current().openPageTarget(fromFile(path as `${string}.md`, page, kind));
    await vi.waitFor(() => expect(loadedPage(page)?.id).toBe(path));
    const byName = vi.mocked(api.pageDelete).getMockImplementation()!;
    vi.mocked(api.pageDelete).mockImplementation(async (...args) => {
      // The core refuses a name two files claim; the window's rule is the same whoever takes the file.
      const answer = page === "Twin" ? "applied" : await byName(...args);
      if (page === "Twin") await disk.current().write(path, null);
      if (order !== "after") await publish();
      return answer;
    });
    const failed = vi.fn();
    expect(await deletePage(page, kind, undefined, undefined, failed), JSON.stringify(failed.mock.calls)).toBe(true);
    if (order === "after") await publish();
    expect((await api.getPageByPath(path))?.id).toBeUndefined();
    await settle();
    return favorites().map(f => f.name);
  }
  it.each([
    ["Foo", "Foo", "page", "pages/Foo.md"], ["Al", "Owner", "page", "pages/Owner.md"],
    [title, title, "journal", journal], ["Journal Alias", title, "journal", journal],
    ["Loose", "Loose", "journal", "journals/Loose.md"],
    ["2026_11_04", title, "journal", journal], ["2026-11-04", title, "journal", journal],
  ] as const)("takes the Favorite %s of %s away", async (text, page, kind, path) => {
    // Only the names say what an alias opens: without them its Favorite stays.
    const stays = order === "never before or after" && ["Al", "Journal Alias"].includes(text) ? [text] : [];
    expect(await remove(text, page, kind, path, [["journals/Loose.md", "- Loose body"]])).toEqual([...stays, "Keep Spelling"]);
  });
  it("keeps the Favorite of a journal file when the page of its title goes", async () => {
    expect(await remove("Twin", "Twin", "page", "pages/Twin.md",
      [["pages/Twin.md", "- Page body"], ["journals/Twin.md", "- Journal body"]])).toEqual(["Twin", "Keep Spelling"]);
  });
});

it("opens the embedded journal's exact file under crossed formats", async () => {
  await fixture("Foo", { crossed: true });
  const root = await embed("2026_04_11");
  root.querySelector<HTMLButtonElement>(".embed-action-source")!.click();
  await settle();
  expect(current().route()).toMatchObject({ path: journal });
});

it.each([title, "2026-11-04", "Journal Alias"])("shares the live journal with an embed of %s", async text => {
  const { api, root } = await fixture(text);
  const dto = (await api.getPageByPath(journal))!;
  expect(loadRoutedPage(dto)).toBeNull();
  setRaw(dto.blocks[0].id, "Working body");
  const source = await embed(text);
  expect(source.textContent).toContain("Working body");
  await edit(source, "Working body", journal, api);
  source.querySelector<HTMLButtonElement>(".embed-action-source")!.click();
  await settle();
  expect(root.textContent).toContain("Edited here");
});

it("reads the saved journal after eviction and ignores a different file occupying its slot", async () => {
  const { api } = await fixture(title);
  const dto = (await api.getPageByPath(journal))!;
  expect(loadRoutedPage(dto)).toBeNull();
  forgetPage(title);
  expect((await embed(title)).textContent).toContain("Journal body");
  forgetPage(title);
  expect(loadRoutedPage({ ...dto, id: "pages/Other.md", blocks: [{ ...dto.blocks[0], raw: "Other body" }] })).toBeNull();
  const source = await embed(title);
  expect(source.textContent).toContain("Journal body");
  expect(source.textContent).not.toContain("Other body");
  expect(api.pageSubmit).not.toHaveBeenCalled();
});

it("edits the undated journal file beside a page alias", async () => {
  const { api } = await fixture("Foo");
  const source = await embed("Briefing");
  await edit(source, "Briefing body", "journals/Briefing.md", api);
  expect((await api.getPageByPath("pages/Owner.md"))?.blocks[0].raw).toBe("Owner body");
});
function background(row: Element, gesture = "middle") {
  row.dispatchEvent(new MouseEvent(gesture === "middle" ? "auxclick" : "click", {
    bubbles: true, button: gesture === "middle" ? 1 : 0, ctrlKey: gesture === "Ctrl", metaKey: gesture === "Cmd",
  }));
}

async function refreshClaims(api: ReturnType<typeof backend>) {
  await refreshPageIndex();
  const { binding, sequence } = JSON.parse(await api.nameSnapshot!());
  applyNameDelta(JSON.stringify({ binding, from: sequence - 1, to: sequence, edits: null }));
  await settle();
}

async function writtenLink(text: string) {
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <InlineText text={`[[${text}]]`} />, host);
  cleanup.push(() => { dispose(); host.remove(); });
  await settle();
  return host.querySelector<HTMLAnchorElement>("a.page-ref")!;
}

describe.each(["Favorite", "link"])("background %s", surface => {
  async function mountRequest(...args: Parameters<typeof fixture>) {
    const mounted = await fixture(...args);
    return surface === "Favorite" ? mounted : { ...mounted, row: await writtenLink(args[0]) };
  }

  it("rechecks the proposed page once on a clean miss", async () => {
    const { api, row } = await mountRequest("Missing");
    background(row);
    await settle();
    vi.mocked(api.getPage).mockClear();
    vi.mocked(api.writtenProposal).mockClear();
    vi.mocked(api.pageInventory).mockClear();
    vi.mocked(api.nameSnapshot!).mockClear();
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    expect(current().route()).toMatchObject({ kind: "page", name: "Missing" });
    expect(vi.mocked(api.getPage).mock.calls).toEqual([["Missing"], ["Missing", "page"]]);
    expect(api.writtenProposal).toHaveBeenCalledTimes(1);
    expect(api.pageInventory).not.toHaveBeenCalled();
    expect(api.nameSnapshot).not.toHaveBeenCalled();
    expect(api.pageSubmit).not.toHaveBeenCalled();
  });

  it("refuses a blank when a file appears between the miss and proposal", async () => {
    const { api, disk, row, root } = await mountRequest("Missing");
    const propose = graphReads(disk.read).writtenProposal;
    vi.mocked(api.writtenProposal).mockImplementationOnce(async text => {
      await disk.current().write("pages/Missing.md", "- Arrived body");
      return propose(text);
    });
    background(row);
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    expect(api.writtenProposal).toHaveBeenCalledWith("Missing");
    expect(current().route()).toMatchObject({ kind: "written", text: "Missing" });
    expect(root.querySelector(".page-load-error")).not.toBeNull();
    expect(api.pageSubmit).not.toHaveBeenCalled();
    const [first, second] = current().tabs();
    current().setActiveTab(first.id);
    await settle();
    current().setActiveTab(second.id);
    await settle();
    expect(root.textContent).toContain("Arrived body");
    expect(api.writtenProposal).toHaveBeenCalledTimes(1);
  });

  it("drops a served proposal after leaving its tab", async () => {
    const { api, disk, row } = await mountRequest("Missing");
    let release!: () => void;
    const wait = new Promise<void>(resolve => { release = resolve; });
    const propose = graphReads(disk.read).writtenProposal;
    vi.mocked(api.writtenProposal).mockImplementationOnce(async text => {
      const result = await propose(text);
      await wait;
      return result;
    });
    background(row);
    const [first, second] = current().tabs();
    current().setActiveTab(second.id);
    try {
      await settle();
      expect(api.writtenProposal).toHaveBeenCalledWith("Missing");
      current().setActiveTab(first.id);
    } finally { release(); }
    await settle();
    expect(current().activeId()).toBe(first.id);
    expect(current().tabs()[1].history).toEqual([{ kind: "written", text: "Missing" }]);
    expect(api.pageSubmit).not.toHaveBeenCalled();
  });


  it.each([
    ["middle", "Foo", "reuse", "pages/Moved.md", "Moved body"],
    ["Ctrl", "Foo", "stale", "pages/Moved.md", "Moved body"],
    ["Cmd", "Foo", "restore", "pages/Moved.md", "Moved body"],
    ["middle", "Al", "transfer", "pages/New.md", "New body"],
    ["Ctrl", "Al", "shadow", "pages/Al.md", "New body"],
    ["Cmd", "Journal Alias", "alias", journal, "Journal body"],
    ["middle", title, "day", journal, "Journal body"],
  ])(`opens a background ${surface} on activation (%s %s %s)`, async (gesture, text, change, path, body) => {
    const { api, root, row, disk, follow, saved, files, original } = await mountRequest(text);
    background(row, gesture);
    await settle();
    expect(current().tabs()).toHaveLength(2);
    const clicks = vi.mocked(api.getPage).mock.calls.length;
    const session = JSON.stringify(buildPersistedSession());
    if (text === "Foo") {
      await disk.current().write(path, "title:: Foo\n\n- Moved body");
      await disk.current().write("pages/Foo.md", "title:: Bar\n\n- Wrong body");
    }
    if (change === "transfer") await disk.current().write("pages/Owner.md", "- Owner body");
    if (text === "Al") await disk.current().write(path, (change === "transfer" ? "alias:: Al\n\n" : "") + "- New body");
    if (change !== "stale") await refreshClaims(api);
    if (change === "restore") resetPaneLayoutToSingle(parsePersistedSession(session)!.snapshots.get("main")!);
    vi.mocked(api.getPage).mockClear();
    vi.mocked(api.getPageByPath).mockClear();
    vi.mocked(api.pageInventory).mockClear();
    vi.mocked(api.nameSnapshot!).mockClear();
    vi.mocked(api.writtenProposal).mockClear();
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    expect(root.textContent).toContain(body);
    expect(root.textContent).not.toContain("Wrong body");
    expect(current().route()).toMatchObject({ path });
    expect(follow).not.toHaveBeenCalled();
    expect(saved).not.toHaveBeenCalled();
    expect(files.get(config)).toBe(original);
    expect(clicks).toBe(0);
    expect(api.pageInventory).not.toHaveBeenCalled();
    expect(api.nameSnapshot).not.toHaveBeenCalled();
    expect(api.writtenProposal).not.toHaveBeenCalled();
    // A real Al also renders the backlink from Owner.
    expect(vi.mocked(api.getPage).mock.calls).toEqual(change === "shadow" ? [[text], ["Owner", "page"]] : [[text]]);
    expect(api.getPageByPath).not.toHaveBeenCalled();
    await edit(root, body, path, api);
    if (text === "Foo") expect((await api.getPageByPath("pages/Foo.md"))?.blocks[0].raw).toBe("Wrong body");
  });

  it.each([true, false])("does not follow a removed background alias, refreshed %s", async refresh => {
    const { api, root, row, disk } = await mountRequest("Al");
    background(row);
    await settle();
    await disk.current().write("pages/Owner.md", "- Owner body");
    if (refresh) await refreshClaims(api);
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    expect(root.textContent).not.toContain("Owner body");
    expect(current().route()).toMatchObject({ name: "Al" });
    expect(root.querySelector(".page-title")?.textContent).toContain("Al");
  });


  it("refuses a blank editor over another title and can retry when the path is free", async () => {
    const { api, root, row, disk } = await mountRequest("Hidden");
    background(row);
    await settle();
    const path = "pages/Hidden.md";
    await disk.current().write(path, "title:: Other Title\n\n- Occupied");
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    expect(current().route()).toEqual({ kind: "written", text: "Hidden" });
    expect(root.querySelector(".page-load-error")?.textContent).toContain("same file name");
    expect(loadedPage("Hidden")).toBeFalsy();
    expect(api.pageSubmit).not.toHaveBeenCalled();
    expect((await api.getPageByPath(path))?.blocks[0].raw).toBe("Occupied");

    await disk.current().write(path, null);
    const { setNavReuseTabs } = await import("./prefs/navSettings");
    setNavReuseTabs(true);
    row.click();
    await settle();
    expect(root.querySelector(".page-load-error")).toBeNull();
    expect(root.querySelector(".page-title")?.textContent).toContain("Hidden");
  });

  it("a late background answer cannot replace a different selection", async () => {
    const { api, root, row } = await mountRequest("Al");
    background(row);
    const first = current().activeId();
    const second = current().tabs().at(-1)!.id;
    current().setActiveTab(second);
    expect(api.getPage).toHaveBeenCalledWith("Al");
    current().setActiveTab(first);
    await settle();
    expect(root.textContent).toContain("Start body");
    expect(current().tabs().at(-1)!.history[0]).toMatchObject({ kind: "written", text: "Al" });
    current().setActiveTab(second);
    await settle();
    expect(root.textContent).toContain("Owner body");
  });

  it("keeps an edited slot when the request's file moved", async () => {
    const { api, disk, row, root } = await mountRequest("Foo");
    const old = (await api.getPageByPath("pages/Foo.md"))!;
    expect(loadRoutedPage(old)).toBeNull();
    setRaw(old.blocks[0].id, "UNSAVED");
    background(row);
    await disk.current().write("pages/Moved.md", "title:: Foo\n\n- Moved body");
    await disk.current().write("pages/Foo.md", "title:: Bar\n\n- Wrong body");
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    expect(current().route()).toMatchObject({ kind: "written", text: "Foo" });
    expect(node(old.blocks[0].id)?.raw).toBe("UNSAVED");
    expect(loadedPage("Foo")?.id).toBe("pages/Foo.md");
    expect(root.textContent).not.toMatch(/Wrong body|Moved body|UNSAVED/);
    expect(api.pageSubmit).not.toHaveBeenCalled();
  });

  it("a renamed and copied pending request resolves independently in each pane", async () => {
    const { api, disk, row } = await mountRequest("Al");
    background(row);
    const main = current();
    main.rewritePages(p => p.name === "Al" ? { name: "Another", pageKind: "page" } : null);
    const snapshot = parsePersistedSession(JSON.stringify(buildPersistedSession()))!.snapshots.get("main")!;
    const other = splitPane("main", "row", { snapshot, focusNew: false })!;
    await settle();
    const second = paneRouter(other);
    second.setActiveTab(second.tabs().at(-1)!.id);
    await settle();
    expect(second.route()).toMatchObject({ path: "pages/Owner.md" });
    await disk.current().write("pages/Owner.md", "- Owner body");
    await disk.current().write("pages/New.md", "alias:: Al\n\n- New body");
    await refreshClaims(api);
    main.setActiveTab(main.tabs().at(-1)!.id);
    await settle();
    expect(main.route()).toMatchObject({ path: "pages/New.md" });
    expect(second.route()).toMatchObject({ path: "pages/Owner.md" });
  });

  it("rejects malformed saved requests including Guides and file destinations", async () => {
    const { row } = await mountRequest("Al");
    background(row);
    const raw = JSON.stringify(buildPersistedSession());
    expect(parsePersistedSession(raw)!.snapshots.get("main")!.tabs).toHaveLength(2);
    for (const fields of [{ text: "Tine-guide/Intro" }, { path: "pages/Al.md" }, { block: "id" }, { text: " " }]) {
      const changed = JSON.stringify(JSON.parse(raw, (_, v) => v?.kind === "written" ? { ...v, ...fields } : v));
      expect(parsePersistedSession(changed)!.snapshots.get("main")!.tabs).toHaveLength(1);
    }
  });

  it("keeps a removed non-date journal alias as a new ordinary page", async () => {
    const { row, disk, root } = await mountRequest("Journal Alias");
    background(row);
    await disk.current().write(journal, "- Journal body");
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    expect(current().route()).toMatchObject({ name: "Journal Alias", pageKind: "page" });
    expect(root.textContent).not.toContain("Journal body");
    expect(root.querySelector(".page-title")?.textContent).toContain("Journal Alias");
    expect(loadedPage("Journal Alias")?.id).toBeUndefined();
  });

  it.each(["Al", "Owner"])("retries a background read when %s changes before admission", async changed => {
    const { row, api, root } = await mountRequest("Al");
    background(row);
    const read = vi.mocked(api.getPage).getMockImplementation()!;
    vi.mocked(api.getPage).mockImplementationOnce(async (...args) => {
      const old = await read(...args);
      invalidatePageRead(changed);
      return old && { ...old, blocks: [{ ...old.blocks[0], raw: "Superseded body" }] };
    });
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    expect(vi.mocked(api.getPage).mock.calls).toEqual([["Al"], ["Al"]]);
    expect(root.textContent).toContain("Owner body");
    expect(root.textContent).not.toContain("Superseded body");
  });

  it("returns to the admitted file after the first visit", async () => {
    const { api, row, root } = await mountRequest("Foo");
    background(row);
    const [first, second] = current().tabs();
    current().setActiveTab(second.id);
    await settle();
    expect(root.textContent).toContain("Old body");
    current().setActiveTab(first.id);
    await settle();
    vi.mocked(api.getPageByPath).mockClear();
    current().setActiveTab(second.id);
    await settle();
    expect(vi.mocked(api.getPageByPath).mock.calls.map(([id]) => id)).toEqual(["pages/Foo.md"]);
  });

  it("opens the requested missing journal day as a proposal", async () => {
    const { row, root } = await mountRequest(title, { absent: true });
    background(row);
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    expect(current().route()).toMatchObject({ day: 20261104, proposed: true, path: journal });
    expect(root.querySelector(".page-title")?.textContent).toContain(title);
  });

  it.each([true, false])("first edit of missing crossed day cold %s", async cold => {
    const { root, row, api } = await mountRequest("2026_11_04", { crossed: true, noApril: true, cold });
    const expected = "journals/2026_04_11.md";
    const before = await api.getPageByPath(journal);
    background(row);
    await settle();
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    expect(loadedPage("2026_11_04")?.proposalPath).toBe(expected);
    expect(api.pageSubmit).not.toHaveBeenCalled();
    const body = root.querySelector(".page")!;
    body.querySelector<HTMLButtonElement>(".page-trailing-block-target")!.click();
    const editor = await vi.waitFor(() => {
      const active = maybeEditorIn(body as HTMLElement);
      expect(active).not.toBeNull();
      return active!;
    });
    editor.input("Only in April");
    editor.element.blur();
    expect(await flushPage("2026_11_04")).toBe(true);
    expect(vi.mocked(api.pageSubmit).mock.calls.map(([, , path]) => path)).toEqual([expected]);
    expect((await api.getPageByPath(expected))?.blocks.map(b => b.raw)).toContain("Only in April");
    expect(await api.getPageByPath(journal)).toEqual(before);
  });

  it.each([
    ["Al", "Owner body", "pages/Owner.md"],
    ["Journal Alias", "Journal body", journal],
  ])("admits and edits the owner of %s with all older slots pinned", async (text, body, path) => {
    const { row, root, api } = await mountRequest(text);
    background(row);
    await settle();
    for (let i = 0; i < 80; i++) {
      const name = "Held " + i;
      cleanup.push(pinPageNearViewport(() => name));
      expect(loadRoutedPage(emptyPage(name, "page"))).toBeNull();
    }
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    expect(root.querySelector(".page-load-error")).toBeNull();
    expect(loadRoutedPage(emptyPage("Another arrival", "page"))).toBeNull();
    expect(current().route()).toMatchObject({ path });
    await edit(root, body, path, api);
    for (let i = 0; i < 80; i++) expect(loadedPage("Held " + i)).toBeDefined();
  });

  it.each([
    [false, "en", "Finish or save that edit first"],
    [true, "en", "Finish or save that edit first"],
    [true, "zh-CN", "请先完成或保存该编辑"],
    [true, "fa", "ابتدا آن ویرایش را تمام یا ذخیره کنید"],
  ] as const)("retries admission and edits the moved file after a draft releases the old slot (close other %s, %s)", async (closeOther, language, instruction) => {
    const { row, root, disk, api } = await mountRequest("Foo");
    expect(loadRoutedPage((await api.getPageByPath("pages/Foo.md"))!)).toBeNull();
    const release = pinPageWhileDrafting(() => "Foo");
    try {
      await setActiveLocale(language);
      const previous = current().activeId();
      background(row);
      await disk.current().write("pages/Moved.md", "title:: Foo\n\n- Moved body");
      await disk.current().write("pages/Foo.md", "title:: Bar\n\n- Wrong body");
      current().setActiveTab(current().tabs().at(-1)!.id);
      await settle();
      expect(root.querySelector(".page-load-error")).not.toBeNull();
      const message = root.querySelector(".page-load-error")!.textContent;
      expect(message).toContain("pages/Foo.md");
      expect(message).toContain("pages/Moved.md");
      expect(message).toContain(instruction);
      if (closeOther) await current().closeTab(previous);
      expect(loadedPage("Foo")?.id).toBe("pages/Foo.md");
    } finally { release(); await setActiveLocale("en"); }
    await settle();
    await edit(root, "Moved body", "pages/Moved.md", api);
    expect((await api.getPageByPath("pages/Foo.md"))?.blocks[0].raw).toBe("Wrong body");
  });

  it("refuses a persistent disagreement after one proposal and inventory refresh", async () => {
    const { row, disk, api, root } = await mountRequest("Al");
    background(row);
    const old = await api.pageInventory();
    await disk.current().write("pages/Owner.md", "- Owner body");
    vi.mocked(api.pageInventory).mockClear().mockResolvedValueOnce(old);
    vi.mocked(api.nameSnapshot!).mockClear();
    vi.mocked(api.writtenProposal).mockClear();
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    expect(api.pageInventory).toHaveBeenCalledTimes(1);
    expect(api.nameSnapshot).not.toHaveBeenCalled();
    expect(api.writtenProposal).toHaveBeenCalledTimes(1);
    expect(current().route()).toMatchObject({ kind: "written", text: "Al" });
    expect(root.querySelector(".page-load-error")).not.toBeNull();
    expect(root.textContent).not.toContain("Owner body");
    expect(api.pageSubmit).not.toHaveBeenCalled();
    const { setNavReuseTabs } = await import("./prefs/navSettings");
    setNavReuseTabs(true);
    row.click();
    await settle();
    expect(api.pageInventory).toHaveBeenCalledTimes(2);
    expect(api.nameSnapshot).not.toHaveBeenCalled();
    expect(api.writtenProposal).toHaveBeenCalledTimes(2);
    expect(root.querySelector(".page-load-error")).toBeNull();
    expect(root.querySelector(".page-title")?.textContent).toContain("Al");
    expect(root.textContent).not.toContain("Owner body");
  });

  it.each([
    ["Foo", "pages/Foo.md", false], ["Al", "pages/Owner.md", false],
    ["Journal Alias", journal, false], ["Al", "pages/Owner.md", true],
  ] as const)("reuses the pending request %s (%s, pinned %s) for the same gesture", async (text, path, pinned) => {
    const { row } = await mountRequest(text);
    const { setNavReuseTabs } = await import("./prefs/navSettings");
    setNavReuseTabs(true);
    if (pinned) current().togglePin(current().activeId());
    background(row);
    await settle();
    const pending = current().tabs().at(-1)!.id;
    row.click();
    await settle();
    expect(current().activeId()).toBe(pending);
    expect(current().tabs()).toHaveLength(2);
    expect(current().route()).toMatchObject({ path });
    expect(current().tabs()[0].history[0]).toMatchObject({ name: "Start" });
  });

  it("claims no PDF companion destination from a pending request", async () => {
    const { row } = await mountRequest("Foo");
    background(row);
    await settle();
    const { findReusableTab } = await import("./navigation/router");
    expect(findReusableTab(current().tabs(), { notesPage: "Foo" })).toBeUndefined();
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    expect(findReusableTab(current().tabs(), { notesPage: "Foo" })?.id).toBe(current().activeId());
  });

  it("retries the active failed request on another plain click without adding history", async () => {
    const { row, disk, api, root } = await mountRequest("Al");
    const { setNavReuseTabs } = await import("./prefs/navSettings");
    setNavReuseTabs(true);
    background(row);
    await settle();
    const tab = current().tabs().at(-1)!;
    vi.mocked(api.getPage).mockRejectedValueOnce(new Error("Transient"));
    current().setActiveTab(tab.id);
    await settle();
    expect(root.querySelector(".page-load-error")).not.toBeNull();
    const { runGlobalCommand } = await import("./actions/keybindings");
    const { rightSidebar } = await import("./ui");
    expect(runGlobalCommand("sidebar/open-current-page")).toBe(true);
    await settle();
    expect(rightSidebar()).toEqual([]);
    setRecentPages([]);
    await disk.current().write("pages/Owner.md", "- Old owner body");
    await disk.current().write("pages/New.md", "alias:: Al\n\n- New body");
    row.click();
    await settle();
    expect(current().activeId()).toBe(tab.id);
    expect(current().tabs()).toHaveLength(2);
    expect(current().activeTab().history).toHaveLength(tab.history.length);
    expect(current().route()).toMatchObject({ path: "pages/New.md" });
    expect(root.querySelector(".page-load-error")).toBeNull();
    expect(recentPages().map(item => item.name)).toEqual(["New"]);
    await edit(root, "New body", "pages/New.md", api);
  });

  it.each(["transfer", "shadow", "removal"])("offers no current page while an alias %s is pending", async change => {
    const { row, disk, api } = await mountRequest("Al");
    const { runGlobalCommand } = await import("./actions/keybindings");
    const { rightSidebar } = await import("./ui");
    const { routedPage, pageTargetFromRoute } = await import("./navigation");
    await disk.current().write("pages/Owner.md", "- Old owner body");
    if (change !== "removal") await disk.current().write(change === "shadow" ? "pages/Al.md" : "pages/Recipient.md",
      (change === "transfer" ? "alias:: Al\n\n" : "") + "- New body");
    background(row);
    await settle();
    const read = vi.mocked(api.getPage).getMockImplementation()!;
    let release!: () => void;
    const wait = new Promise<void>(resolve => { release = resolve; });
    vi.mocked(api.getPage).mockImplementationOnce(async (...args) => { await wait; return read(...args); });
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    try {
      expect(runGlobalCommand("sidebar/open-current-page")).toBe(true);
      await settle();
      expect(rightSidebar()).toEqual([]);
      expect(pageTargetFromRoute(current().route())).toBeNull();
      expect(routedPage()).toBeUndefined();
      current().zoomOut();
      expect(current().route()).toMatchObject({ kind: "written", text: "Al" });
    } finally { release(); }
    await settle();
    const name = change === "transfer" ? "Recipient" : "Al";
    expect(routedPage()?.name).toBe(name);
    expect(runGlobalCommand("sidebar/open-current-page")).toBe(true);
    await settle();
    expect(rightSidebar()[0]).toMatchObject({ name });
  });

  async function snapshotWithRequest(text: string) {
    const { row } = await mountRequest(text);
    background(row);
    await settle();
    const snapshot = parsePersistedSession(JSON.stringify(buildPersistedSession()))!.snapshots.get("main")!;
    expect(snapshot.tabs).toHaveLength(2);
    setRecentPages([{ name: "Start", kind: "page", path: "pages/Start.md" }]);
    return snapshot;
  }

  it.each([
    { split: false, text: "Al" }, { split: true, text: "Al" },
    { split: false, text: "Absent" }, { split: true, text: "Absent" },
  ])(`restoring a pending ${surface} preserves Recent ($text, split $split)`, async ({ split, text }) => {
    const snapshot = await snapshotWithRequest(text);
    snapshot.activeIndex = 1;
    const id = split ? splitPane("main", "row", { snapshot, focusNew: false })! : "main";
    if (!split) resetPaneLayoutToSingle(snapshot);
    await settle();
    expect(paneRouter(id).route()).toMatchObject({ kind: "page", name: text === "Al" ? "Owner" : text });
    if (text === "Al") expect(document.body.textContent).toContain("Owner body");
    expect(recentPages().map(item => item.name)).toEqual(["Start"]);
  });

  it(`promotes a ${surface} activated after restore`, async () => {
    resetPaneLayoutToSingle(await snapshotWithRequest("Al"));
    await settle();
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    expect(recentPages().map(item => item.name)).toEqual(["Owner", "Start"]);
  });
});

it.each(["selected", "file", "guide", "tag", "written"])("keeps the click provenance of a %s reference", async variant => {
  const { root } = await fixture("Al");
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => {
    switch (variant) {
      case "selected": return <PageRef name="Owner" origin="selected" />;
      case "file": return <PageRef name="Foo" file />;
      case "guide": return <PageRef name="Tine-guide/Tine Guide" origin="written" />;
      case "tag": return <InlineText text="#Foo" />;
      default: return <InlineText text="[[Al]]" />;
    }
  }, host);
  cleanup.push(() => { dispose(); host.remove(); });
  await settle();
  background(host.querySelector("a")!);
  await settle();
  expect(root.textContent).toContain("Start body");
  const tab = current().tabs().at(-1)!;
  const route = tab.history[tab.pos];
  expect(current().tabs()).toHaveLength(2);
  if (variant === "tag" || variant === "written") {
    expect(route).toMatchObject({ kind: "written", text: variant === "tag" ? "Foo" : "Al" });
  } else {
    expect(route.kind).toBe("page");
    if (variant === "file") expect(route).toMatchObject({ path: "pages/Foo.md" });
  }
});

it("reuses a pending written reference after a plain click", async () => {
  const { root } = await fixture("Al");
  const { setNavReuseTabs } = await import("./prefs/navSettings");
  setNavReuseTabs(true);
  const link = await writtenLink("Al");
  background(link);
  await settle();
  const tab = current().tabs().at(-1)!;
  link.click();
  await settle();
  expect(current().activeId()).toBe(tab.id);
  expect(root.textContent).toContain("Owner body");
});

it("plain open with reuse off uses the display destination once", async () => {
  const { api, root } = await fixture("Al");
  const { setNavReuseTabs } = await import("./prefs/navSettings");
  const ref = await writtenLink("Al");
  background(ref);
  await settle();
  const router = current();
  const initial = router.activeId();
  const target = vi.spyOn(await import("./names/inventory"), "describeWritten");
  setNavReuseTabs(false);
  try {
    vi.mocked(api.getPage).mockClear();
    vi.mocked(api.pageInventory).mockClear();
    expect(router.reusePendingWritten("Al")).toBe(false);
    expect(api.getPage).not.toHaveBeenCalled();
    expect(api.pageInventory).not.toHaveBeenCalled();
    target.mockClear();
    ref.click();
    expect(target.mock.calls.filter(([name]) => name === "Al")).toHaveLength(1);
    await settle();
    expect(router.activeId()).toBe(initial);
    expect(root.textContent).toContain("Owner body");
    expect(router.tabs().at(-1)!.history[0]).toEqual({ kind: "written", text: "Al" });
  } finally { setNavReuseTabs(true); }
});


it("keeps each spelling in its tab title until activation, including after reopening", async () => {
  await fixture("Foo");
  for (const text of ["Foo", "foo"]) {
    background(await writtenLink(text));
    await settle();
    expect(routeTitle(current().tabs().at(-1)!.history[0])).toBe(text);
  }
  expect(current().tabs()).toHaveLength(3);
  const [, upper, lower] = current().tabs();
  await current().closeTab(lower.id);
  current().reopenClosedTab();
  await settle();
  expect(current().route()).toMatchObject({ path: "pages/Foo.md" });
  current().setActiveTab(upper.id);
  await settle();
  expect(current().route()).toMatchObject({ path: "pages/Foo.md" });
});

it("asks for a nested link's name without its own brackets in the background", async () => {
  const { api } = await fixture("Al");
  const router = current();
  const before = router.activeId();
  const host = document.createElement("div");
  document.body.append(host);
  const text = "[[a [[b]] c]]";
  const dispose = render(() => <InlineText text={text} />, host);
  cleanup.push(() => { dispose(); host.remove(); });
  await settle();
  const link = host.querySelector("a.page-ref")!;
  expect(link).toBeTruthy();
  vi.mocked(api.getPage).mockClear();
  background(link);
  await settle();
  expect(router.activeId()).toBe(before);
  expect(router.tabs()).toHaveLength(2);
  expect(router.tabs().at(-1)!.history).toEqual([{ kind: "written", text: "a [[b]] c" }]);
  expect(api.getPage).not.toHaveBeenCalled();
});

it.each([
  ["ordinary", false], ["Favorite", false], ["link", false],
  ["ordinary", true], ["Favorite", true], ["link", true],
] as const)("closing a background tab preserves the active %s read and edit (parent %s)", async (kind, parent) => {
  const { api, root, row } = await fixture("Al");
  const router = current();
  const first = router.activeId();
  if (kind === "ordinary") router.openInNewTab({ kind: "page", name: "Owner", pageKind: "page" });
  else background(kind === "Favorite" ? row : await writtenLink("Al"));
  await settle();
  const second = router.tabs().at(-1)!.id;
  if (parent) router.moveTabInTree(second, null, 1);
  expect(router.tabs().at(-1)?.parent).toBe(parent ? first : null);
  const read = vi.mocked(api.getPage).getMockImplementation()!;
  let release!: () => void;
  const wait = new Promise<void>(resolve => { release = resolve; });
  vi.mocked(api.getPage).mockClear().mockImplementationOnce(async (...args) => { await wait; return read(...args); });
  router.setActiveTab(second);
  try {
    expect(api.getPage).toHaveBeenCalled();
    await router.closeTab(first);
    await settle();
    expect(router.activeId()).toBe(second);
    expect(router.tabs()).toHaveLength(1);
    expect(router.tabs()[0].parent).toBeNull();
    expect(root.textContent).not.toContain("Owner body");
  } finally { release(); }
  await settle();
  await edit(root, "Owner body", "pages/Owner.md", api);
});

it.each(["other", "active", "return"])("a day open follows only its original visit (%s)", async action => {
  const { api, root } = await fixture("Al");
  const router = current();
  const first = router.activeId();
  router.openInNewTab({ kind: "page", name: "Owner", pageKind: "page" });
  const second = router.tabs().at(-1)!.id;
  const read = vi.mocked(api.journalDay).getMockImplementation()!;
  let release!: () => void;
  const wait = new Promise<void>(resolve => { release = resolve; });
  vi.mocked(api.journalDay).mockClear().mockImplementationOnce(async day => { await wait; return read(day); });
  const pending = openJournalDay(20261104, "here", router);
  try {
    expect(api.journalDay).toHaveBeenCalledWith(20261104);
    if (action === "return") {
      router.setActiveTab(second);
      router.setActiveTab(first);
    } else await router.closeTab(action === "active" ? first : second);
    await settle();
  } finally { release(); }
  await pending;
  await settle();
  expect(router.activeId()).toBe(action === "active" ? second : first);
  if (action === "other") {
    expect(router.route()).toMatchObject({ kind: "page", day: 20261104, path: journal });
    expect(root.textContent).toContain("Journal body");
  } else expect(router.route()).toMatchObject({ kind: "page", name: action === "active" ? "Owner" : "Start" });
});
it("proposes the same unclaimed name and day as the current snapshot under crossed formats", async () => {
  const { api } = await fixture("Foo", { crossed: true, noApril: true, absent: true });
  for (const name of ["Foo", "Al"]) expect(await api.writtenProposal(name)).toBeNull();
  expect(writtenProposal((await api.writtenProposal("2026_11_04"))!)).toMatchObject({ day: 20260411, path: "journals/2026_04_11.md", proposed: true });
  expect(writtenProposal((await api.writtenProposal(" Missing "))!)).toEqual({ name: "Missing", pageKind: "page" });
});

function holdNextRead(api: ReturnType<typeof backend>) {
  let release!: () => void;
  const wait = new Promise<void>(resolve => { release = resolve; });
  const read = vi.mocked(api.getPage).getMockImplementation()!;
  vi.mocked(api.getPage).mockClear().mockImplementationOnce(async (...args) => {
    const value = await read(...args);
    await wait;
    return value;
  });
  return release;
}

it.each(["link", "Favorite"])("immediate %s uses the current host owner after an unseen transfer", async surface => {
  const { api, root, row, disk, follow } = await fixture("Al");
  const click = surface === "link" ? await writtenLink("Al") : row;
  await disk.current().write("pages/Owner.md", "- Retired body");
  await disk.current().write("pages/Recipient.md", "alias:: Al\n\n- Recipient body");
  vi.mocked(api.getPage).mockClear();
  click.click();
  await settle();
  expect(root.textContent).not.toContain("Retired body");
  expect(current().route()).toMatchObject({ name: "Recipient", path: "pages/Recipient.md" });
  expect(follow).not.toHaveBeenCalled();
  await edit(root, "Recipient body", "pages/Recipient.md", api);
});

it.each(["link", "Favorite"])("immediate %s cannot steal a newer visit", async surface => {
  const { api, row, root } = await fixture("Al");
  const click = surface === "link" ? await writtenLink("Al") : row;
  const release = holdNextRead(api);
  const r = current();
  try {
    click.click();
    await settle();
    expect(api.getPage).toHaveBeenCalled();
    r.openInNewTab({ kind: "page", name: "Foo", path: "pages/Foo.md", pageKind: "page" }, true);
    await settle();
    expect(root.textContent).toContain("Old body");
  } finally { release(); }
  await settle();
  expect(r.route()).toMatchObject({ name: "Foo", path: "pages/Foo.md" });
  expect(root.textContent).toContain("Old body");
  expect(api.pageSubmit).not.toHaveBeenCalled();
});

it.each(["link", "Favorite"])("removed alias on %s does not edit the former owner", async surface => {
  const { api, root, row, disk } = await fixture("Al");
  const click = surface === "link" ? await writtenLink("Al") : row;
  await disk.current().write("pages/Owner.md", "- Retired body");
  click.click();
  await settle();
  const before = current().route();
  const body = root.querySelector(".page")!;
  body.querySelector<HTMLButtonElement>(".page-trailing-block-target")!.click();
  const editor = await vi.waitFor(() => {
    const active = maybeEditorIn(body as HTMLElement);
    expect(active).not.toBeNull();
    return active!;
  });
  editor.input("Write through Al");
  editor.element.blur();
  expect(before).toMatchObject({ kind: "page", name: "Al" });
  expect(await flushPage("Al")).toBe(true);
  const former = await api.getPageByPath("pages/Owner.md");
  const fresh = await api.getPageByPath("pages/Al.md");
  expect(former?.blocks.map(b => b.raw)).toEqual(["Retired body"]);
  expect(fresh?.blocks.map(b => b.raw)).toContain("Write through Al");
});

it.each(["link", "Favorite"])("Shift on %s opens a pending drawer and edits only the confirmed owner", async surface => {
  const { api, root, row, disk } = await fixture("Al");
  const click = surface === "link" ? await writtenLink("Al") : row;
  await disk.current().write("pages/Owner.md", "- Retired body");
  await disk.current().write("pages/Recipient.md", "alias:: Al\n\n- Recipient body");
  const release = holdNextRead(api);
  try {
    click.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey: true }));
    expect(rightSidebar()[0]).toMatchObject({ name: "Al", written: true });
    await settle();
    expect(api.getPage).toHaveBeenCalledWith("Al");
    expect(document.activeElement).toBe(root.querySelector(".rs-item-toggle"));
    expect(root.querySelector(".rs-item .page-trailing-block-target")).toBeNull();
    expect(root.querySelector(".rs-item [data-block-id]")).toBeNull();
  } finally { release(); }
  await settle();
  expect(document.activeElement).toBe(root.querySelector(".rs-item-toggle"));
  expect(rightSidebar()[0]).toMatchObject({ name: "Recipient", path: "pages/Recipient.md" });
  await edit(root.querySelector(".rs-item")!, "Recipient body", "pages/Recipient.md", api);
  expect((await api.getPageByPath("pages/Owner.md"))?.blocks[0].raw).toBe("Retired body");
});

it("closing the pending sidebar before the host reply prevents resurrection", async () => {
  const { api, row } = await fixture("Al");
  const release = holdNextRead(api);
  try {
    row.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey: true }));
    await settle();
    expect(api.getPage).toHaveBeenCalledWith("Al");
    closeRightSidebarItem(0);
  } finally { release(); }
  await settle();
  expect(rightSidebar()).toEqual([]);
  expect(api.pageSubmit).not.toHaveBeenCalled();
});

  it.each([true, false])("sidebar first edit of missing crossed day cold %s", async cold => {
    const { root, row, api } = await fixture("2026_11_04", { crossed: true, noApril: true, cold });
    const expected = "journals/2026_04_11.md";
    const before = await api.getPageByPath(journal);
    row.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey: true }));
    await settle();
    expect(loadedPage("2026_11_04")?.proposalPath).toBe(expected);
    expect(api.pageSubmit).not.toHaveBeenCalled();
    const body = root.querySelector(".rs-item")!;
    body.querySelector<HTMLButtonElement>(".page-trailing-block-target")!.click();
    const editor = await vi.waitFor(() => {
      const active = maybeEditorIn(body as HTMLElement);
      expect(active).not.toBeNull();
      return active!;
    });
    editor.input("Only in April");
    editor.element.blur();
    expect(await flushPage("2026_11_04")).toBe(true);
    expect(vi.mocked(api.pageSubmit).mock.calls.map(([, , path]) => path)).toEqual([expected]);
    expect((await api.getPageByPath(expected))?.blocks.map(b => b.raw)).toContain("Only in April");
    expect(await api.getPageByPath(journal)).toEqual(before);
  });

it.each(["link", "Favorite"])("Alt on %s keeps the source and edits the current owner", async surface => {
  const { api, root, row, disk } = await fixture("Al");
  const click = surface === "link" ? await writtenLink("Al") : row;
  await disk.current().write("pages/Owner.md", "- Retired body");
  await disk.current().write("pages/Recipient.md", "alias:: Al\n\n- Recipient body");
  const before = current().route();
  click.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, altKey: true }));
  const other = paneRouter(layoutPaneIds()[1]);
  expect(other.route()).toEqual({ kind: "written", text: "Al" });
  await settle();
  expect(current().route()).toEqual(before);
  expect(other.route()).toMatchObject({ name: "Recipient", path: "pages/Recipient.md" });
  expect(other.activeTab().history[0]).toEqual(before);
  await edit(root, "Recipient body", "pages/Recipient.md", api);
  expect((await api.getPageByPath("pages/Owner.md"))?.blocks[0].raw).toBe("Retired body");
});
it("a failed pending tab can be left by opening a different Favorite", async () => {
  const { row, api, root } = await fixture("Al");
  vi.mocked(api.getPage).mockRejectedValueOnce(new Error("Transient"));
  current().openInNewTab({ kind: "written", text: "Foo" }, true);
  await settle();
  expect(root.querySelector(".page-load-error")).not.toBeNull();
  row.click();
  await settle();
  expect(current().route()).toMatchObject({ name: "Owner", path: "pages/Owner.md" });
  expect(root.textContent).toContain("Owner body");
});
it("an older pending tab finishing first does not cancel a newer Favorite", async () => {
  const { row, api, root } = await fixture("Al");
  const read = vi.mocked(api.getPage).getMockImplementation()!;
  let first!: () => void, second!: () => void;
  const waitFirst = new Promise<void>(resolve => { first = resolve; });
  const waitSecond = new Promise<void>(resolve => { second = resolve; });
  vi.mocked(api.getPage).mockClear().mockImplementation(async (...args) => {
    const value = await read(...args);
    if (args[0] === "Foo") await waitFirst;
    if (args[0] === "Al") await waitSecond;
    return value;
  });
  try {
    current().openInNewTab({ kind: "written", text: "Foo" }, true);
    await settle();
    expect(api.getPage).toHaveBeenCalledWith("Foo");
    row.click();
    await settle();
    expect(api.getPage).toHaveBeenCalledWith("Al");
    first();
    await settle();
    expect(root.textContent).toContain("Old body");
  } finally { first(); second(); }
  await settle();
  expect(current().route()).toMatchObject({ name: "Owner", path: "pages/Owner.md" });
  expect(root.textContent).toContain("Owner body");
});
it("an edit started on the source while a Favorite is waiting keeps the caret", async () => {
  const { row, api, root } = await fixture("Al");
  const release = holdNextRead(api);
  try {
    row.click();
    await settle();
    expect(api.getPage).toHaveBeenCalledWith("Al");
    const block = root.querySelector<HTMLElement>(".page [data-block-id]")!;
    pointerClick(block.querySelector(".block-content")!);
    const editor = await vi.waitFor(() => editorIn(root, block.dataset.blockId!));
    editor.input("Keep typing");
  } finally { release(); }
  await settle();
  expect(current().route()).toMatchObject({ name: "Start" });
  expect(maybeEditorIn(root)).not.toBeNull();
});
it("an unrelated replacement of a pending route retires a delayed click", async () => {
  const { row, api, root } = await fixture("Al");
  vi.mocked(api.getPage).mockRejectedValueOnce(new Error("Transient"));
  current().openInNewTab({ kind: "written", text: "Foo" }, true);
  await settle();
  expect(root.querySelector(".page-load-error")).not.toBeNull();
  const release = holdNextRead(api);
  const next = { kind: "page", name: "Start", path: "pages/Start.md", pageKind: "page" } as const;
  try {
    row.click();
    await settle();
    expect(api.getPage).toHaveBeenCalledWith("Al");
    current().replaceActiveRoute(next);
    await settle();
  } finally { release(); }
  await settle();
  expect(current().route()).toEqual(next);
  expect(root.textContent).toContain("Start body");
});
it("replaces a pending card in place and drops conflicting page and block owners", async () => {
  const { root, row, api } = await fixture("Al");
  const release = holdNextRead(api);
  try {
    row.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey: true }));
    await settle();
    expect(api.getPage).toHaveBeenCalledWith("Al");
    const pending = rightSidebar()[0];
    expect(pending).toMatchObject({ name: "Al", written: true });
    if (pending.kind !== "page") throw new Error("Missing pending card");
    const foo = { kind: "page", pageKind: "page", name: "Foo", collapsed: true } as const;
    applySidebarSession({ rightSidebar: true, rightSidebarItems: [
      foo, pending,
      { kind: "page", name: "Owner", pageKind: "page", path: "pages/Twin.md", collapsed: true },
      { kind: "block", page: "Owner", pageKind: "page", path: "pages/Twin.md", uuid: "old", collapsed: true },
    ] });
    const first = root.querySelector<HTMLButtonElement>(".rs-item-toggle")!;
    first.focus();
    release();
    await settle();
    expect(rightSidebar()).toEqual([foo, { kind: "page", name: "Owner", pageKind: "page", path: "pages/Owner.md" }]);
    expect(document.activeElement).toBe(first);
  } finally { release(); }
  await settle();
  expect(rightSidebar()).toHaveLength(2);
  expect(api.pageSubmit).not.toHaveBeenCalled();
});

it("persists a sidebar proposal by spelling under crossed formats", async () => {
  const { row } = await fixture("2026_11_04", { crossed: true, noApril: true });
  row.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey: true }));
  await settle();
  const card = rightSidebar()[0];
  expect(card).toMatchObject({ day: 20260411, proposed: true, path: "journals/2026_04_11.md" });
  const persisted = sidebarSession().rightSidebarItems![0];
  expect(persisted).toMatchObject({ name: "2026_11_04", written: true });
  expect(persisted).not.toHaveProperty("path");
  expect(persisted).not.toHaveProperty("day");
});
it.each([
  ["en", "Finish or save that edit first"],
  ["zh-CN", "请先完成或保存该编辑"],
  ["fa", "ابتدا آن ویرایش را تمام یا ذخیره کنید"],
] as const)("Shift explains the held file in %s and retries after release", async (language, instruction) => {
  const { row, disk, root, api } = await fixture("Foo");
  expect(loadRoutedPage((await api.getPageByPath("pages/Foo.md"))!)).toBeNull();
  const release = pinPageWhileDrafting(() => "Foo");
  try {
    await setActiveLocale(language);
    await disk.current().write("pages/Moved.md", "title:: Foo\n\n- Moved body");
    await disk.current().write("pages/Foo.md", "title:: Bar\n\n- Wrong body");
    row.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey: true }));
    await settle();
    const card = root.querySelector(".rs-item")!;
    expect(card.textContent).toContain("pages/Foo.md");
    expect(card.textContent).toContain("pages/Moved.md");
    expect(card.textContent).toContain(instruction);
    expect(card.querySelector("[data-block-id]")).toBeNull();
    expect(loadedPage("Foo")?.id).toBe("pages/Foo.md");
    expect(api.pageSubmit).not.toHaveBeenCalled();
  } finally { release(); await setActiveLocale("en"); }
  await settle();
  await edit(root.querySelector(".rs-item")!, "Moved body", "pages/Moved.md", api);
  expect((await api.getPageByPath("pages/Foo.md"))?.blocks[0].raw).toBe("Wrong body");
});

it("Shift retains focus through immediate admission", async () => {
  const { row, root } = await fixture("Al");
  row.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey: true }));
  await settle();
  expect(rightSidebar()[0]).toMatchObject({ name: "Owner", path: "pages/Owner.md" });
  expect(document.activeElement).toBe(root.querySelector(".rs-item-toggle"));
});
it("Find excludes a cached page until its written card admits it", async () => {
  const { api, root } = await fixture("Foo");
  const releasePin = pinPageNearViewport(() => "Foo");
  cleanup.push(releasePin);
  loadRoutedPage((await api.getPage("Foo"))!);
  const release = holdNextRead(api);
  try {
    openWrittenSidebar("Foo");
    await settle();
    expect(loadedPage("Foo")).toBeTruthy();
    expect(root.querySelector(".rs-item [data-block-id]")).toBeNull();
    openInPageFind();
    setInPageFindQuery("Old body");
    await settle();
    expect(inPageFindMatches()).toHaveLength(0);
    release();
    await settle();
    expect(root.querySelector(".rs-item [data-block-id]")).toBeTruthy();
    await vi.waitFor(() => expect(inPageFindMatches()).toHaveLength(1));
  } finally { release(); closeInPageFind(); }
});

it.each(["selected", "written", "moved", "drag-pending", "expand-all", "restore"])("late alias respects a newer %s card", async kind => {
  const { api } = await fixture("Al");
  let release!: () => void;
  const wait = new Promise<void>(resolve => { release = resolve; });
  const read = vi.mocked(api.getPage).getMockImplementation()!;
  vi.mocked(api.getPage).mockImplementation(async (...args) => {
    const value = await read(...args);
    if (args[0] === "Al") await wait;
    return value;
  });
  try {
    openWrittenSidebar("Al");
    await settle();
    expect(api.getPage).toHaveBeenCalledWith("Al");
    if (kind === "written") openWrittenSidebar("Owner");
    else openSidebarTarget(fromRow({ name: "Owner", pageKind: "page", path: "pages/Owner.md" }));
    await settle();
    expect(rightSidebar()[0]).toMatchObject({ name: "Owner", path: "pages/Owner.md" });
    expect(rightSidebar()[1]).toMatchObject({ name: "Al", written: true });
    setRightSidebarItemCollapsed(0, true);
    if (kind === "moved") moveRightSidebarItem(0, 1);
    if (kind === "drag-pending") moveRightSidebarItem(1, 0);
    if (kind === "expand-all" || kind === "restore") {
      moveRightSidebarItem(0, 1);
      if (kind === "restore") restoreHistorySidebarContext(captureHistorySidebarContext());
      else setAllRightSidebarItemsCollapsed(false);
    }
    await settle();
    expect(rightSidebar().some(item => item.kind === "page" && item.written)).toBe(true);
  } finally { release(); }
  await settle();
  expect(rightSidebar()).toHaveLength(1);
  expect(rightSidebar()[0]).toMatchObject({ name: "Owner", path: "pages/Owner.md", collapsed: kind !== "expand-all" });
});

it.each([false, true])("background Home keeps its pane, closed %s", async closed => {
  const { api } = await fixture("Al");
  const main = current();
  const other = splitPane("main", "row", { focusNew: true })!;
  await settle();
  const source = paneRouter(other);
  expect(current()).toBe(source);
  const before = main.tabs().length, n = source.tabs().length;
  const release = holdNextRead(api);
  const request = openHomeBackground("Al");
  if (closed) closePane(other);
  else focusPane("main");
  release();
  await request;
  await settle();
  expect(current()).toBe(main);
  expect(main.tabs()).toHaveLength(before);
  if (!closed) {
    expect(source.tabs()).toHaveLength(n + 1);
    expect(source.tabs().at(-1)!.history).toMatchObject([{ path: "pages/Owner.md" }]);
  }
});

it.each(["home", "day"])("the last foreground visit wins over a pending %s", async kind => {
  const { api, root } = await fixture("Al");
  setGraphMeta({ ...graphMeta()!, default_home: "Foo" });
  const link = await writtenLink("Al");
  let first!: () => void, second!: () => void;
  const older = new Promise<void>(resolve => { first = resolve; });
  const newer = new Promise<void>(resolve => { second = resolve; });
  const page = vi.mocked(api.getPage).getMockImplementation()!;
  const day = vi.mocked(api.journalDay).getMockImplementation()!;
  vi.mocked(api.getPage).mockClear().mockImplementation(async (...args) => {
    if (args[0] === "Foo") await older;
    if (args[0] === "Al") await newer;
    return page(...args);
  });
  vi.mocked(api.journalDay).mockClear().mockImplementationOnce(async n => { await older; return day(n); });
  const prior = kind === "home" ? openConfiguredHomePage() : openJournalDay(20261104, "here");
  try {
    if (kind === "home") expect(api.getPage).toHaveBeenCalledWith("Foo");
    else expect(api.journalDay).toHaveBeenCalledWith(20261104);
    link.click();
    await settle();
    expect(api.getPage).toHaveBeenCalledWith("Al");
    first();
    await prior;
    await settle();
    expect(current().route()).toMatchObject({ name: "Start" });
  } finally { first(); second(); }
  await settle();
  expect(current().route()).toMatchObject({ path: "pages/Owner.md" });
  await edit(root, "Owner body", "pages/Owner.md", api);
});

it("a newer explicit block waits for the pending page's physical owner", async () => {
  const { api } = await fixture("Foo");
  const release = holdNextRead(api);
  try {
    openWrittenSidebar("Foo");
    await settle();
    openBlockInSidebar({ uuid: "saved", page: "Foo", pageKind: "page", path: "pages/Foo.md" });
    expect(rightSidebar()[1]).toMatchObject({ written: true });
  } finally { release(); }
  await settle();
  expect(rightSidebar()).toMatchObject([{ kind: "block" }, { kind: "page", path: "pages/Foo.md" }]);
});

it("Open as page keeps a pending day's first edit on the proposed file", async () => {
  const { root, row, api } = await fixture("2026_11_04", { crossed: true, noApril: true });
  const expected = "journals/2026_04_11.md";
  const before = await api.getPageByPath(journal);
  row.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey: true }));
  await settle();
  expect(rightSidebar()[0]).toMatchObject({ day: 20260411, proposed: true, path: expected });
  root.querySelector<HTMLButtonElement>("[data-right-sidebar-item-actions]")!.click();
  await settle();
  document.querySelector<HTMLButtonElement>('[data-right-sidebar-item-action="open-as-page"]')!.click();
  await settle();
  expect(current().route()).toMatchObject({ day: 20260411, proposed: true, path: expected });
  closeRightSidebarItem(0);
  await settle();
  root.querySelector<HTMLButtonElement>(".page-trailing-block-target")!.click();
  const active = await vi.waitFor(() => {
    const editor = maybeEditorIn(root);
    expect(editor).not.toBeNull();
    return editor!;
  });
  active.input("Only in April");
  active.element.blur();
  expect(await flushPage("2026_11_04")).toBe(true);
  expect(vi.mocked(api.pageSubmit).mock.calls.map(([, , path]) => path)).toEqual([expected]);
  expect((await api.getPageByPath(expected))?.blocks.map(b => b.raw)).toContain("Only in April");
  expect(await api.getPageByPath(journal)).toEqual(before);
});


it.each(["home", "day"])("the last %s visit wins over a pending written click", async kind => {
  const { api } = await fixture("Al");
  setGraphMeta({ ...graphMeta()!, default_home: "Foo" });
  const link = await writtenLink("Al");
  const release = holdNextRead(api);
  let finish!: () => void;
  const wait = new Promise<void>(resolve => { finish = resolve; });
  try {
    link.click();
    await settle();
    expect(api.getPage).toHaveBeenCalledWith("Al");
    const page = vi.mocked(api.getPage).getMockImplementation()!;
    const day = vi.mocked(api.journalDay).getMockImplementation()!;
    vi.mocked(api.getPage).mockImplementationOnce(async (...args) => { await wait; return page(...args); });
    vi.mocked(api.journalDay).mockImplementationOnce(async n => { await wait; return day(n); });
    const later = kind === "home" ? openConfiguredHomePage() : openJournalDay(20261104, "here");
    release();
    await settle();
    expect(current().route()).toMatchObject({ name: "Start" });
    finish();
    await later;
    await settle();
    expect(current().route()).toMatchObject({ path: kind === "home" ? "pages/Foo.md" : journal });
  } finally { release(); finish(); }
});

describe.each(["textarea", "cm6"] as const)("continued edits in %s", engine => {
  useEditorKind(engine);
  it.each(["caret", "home", "day"])("typing in the same editor retires a delayed %s visit", async kind => {
    const { api, root } = await fixture("Al");
    const { followLinkUnderCaret } = await import("./actions/followLink");
    setGraphMeta({ ...graphMeta()!, default_home: "Foo" });
    const block = root.querySelector<HTMLElement>(".page [data-block-id]")!;
    pointerClick(block.querySelector(".block-content")!);
    const editor = await vi.waitFor(() => editorIn(root, block.dataset.blockId!));
    editor.input("[[Al]]", 3);
    await settle();
    const day = vi.mocked(api.journalDay).getMockImplementation()!;
    const page = vi.mocked(api.getPage).getMockImplementation()!;
    let release!: () => void;
    const wait = new Promise<void>(resolve => { release = resolve; });
    vi.mocked(api.getPage).mockClear().mockImplementationOnce(async (...args) => { await wait; return page(...args); });
    vi.mocked(api.journalDay).mockClear().mockImplementationOnce(async n => { await wait; return day(n); });
    try {
      if (kind === "day") void openJournalDay(20261104, "here");
      else if (kind === "home") void openConfiguredHomePage();
      else expect(followLinkUnderCaret()).toBe(true);
      await settle();
      if (kind === "day") expect(api.journalDay).toHaveBeenCalledWith(20261104);
      else expect(api.getPage).toHaveBeenCalledWith(kind === "home" ? "Foo" : "Al");
      editor.input("[[Al]] Still typing");
      await settle();
      expect(node(block.dataset.blockId!)?.raw).toBe("[[Al]] Still typing");
    } finally { release(); }
    await settle();
    expect(current().route()).toMatchObject({ name: "Start" });
    expect(maybeEditorIn(root)?.value()).toBe("[[Al]] Still typing");
    expect(await flushPage("Start")).toBe(true);
    expect((await api.getPageByPath("pages/Start.md"))?.blocks[0].raw).toBe("[[Al]] Still typing");
  });
});

it.each(["home", "day"])("reuse in current waiting tab retires %s", async kind => {
  const { api, row } = await fixture("Al");
  const { setNavReuseTabs } = await import("./prefs/navSettings");
  setNavReuseTabs(true);
  setGraphMeta({ ...graphMeta()!, default_home: "Foo" });
  let release!: () => void, finish!: () => void;
  const wait = new Promise<void>(resolve => { release = resolve; });
  const waitOther = new Promise<void>(resolve => { finish = resolve; });
  const page = vi.mocked(api.getPage).getMockImplementation()!;
  const day = vi.mocked(api.journalDay).getMockImplementation()!;
  vi.mocked(api.getPage).mockImplementation(async (...args) => {
    if (args[0] === "Al") await wait;
    if (args[0] === "Foo") await waitOther;
    return page(...args);
  });
  vi.mocked(api.journalDay).mockImplementationOnce(async n => { await waitOther; return day(n); });
  try {
    background(row);
    await settle();
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    expect(current().route()).toMatchObject({ kind: "written", text: "Al" });
    const old = kind === "day" ? openJournalDay(20261104, "here") : openConfiguredHomePage();
    const before = current().route();
    row.click();
    await settle();
    expect(current().route()).not.toBe(before);
    finish();
    await old;
    await settle();
    expect(current().route()).toMatchObject({ kind: "written", text: "Al" });
    release();
    await settle();
    expect(current().route()).toMatchObject({ path: "pages/Owner.md" });
  } finally { release(); finish(); }
});

it.each(["link", "Favorite"])("a stale pathless tab cannot redirect a written %s to a replacement", async surface => {
  const { api, root, row, disk } = await fixture("Bar");
  const { setNavReuseTabs } = await import("./prefs/navSettings");
  setNavReuseTabs(true);
  const router = current();
  router.openInNewTab({ kind: "page", name: "Foo", pageKind: "page" }, false);
  const previous = router.tabs().at(-1)!;
  await settle();
  expect(router.tabRoute(previous)).toEqual({ kind: "page", name: "Foo", pageKind: "page" });
  await disk.current().write("pages/Foo.md", "title:: Bar\n\n- Desired body");
  await disk.current().write("pages/Replacement.md", "title:: Foo\n\n- Replacement body");
  const replacement = await api.getPageByPath("pages/Replacement.md");
  expect((await api.getPage("Bar"))?.id).toBe("pages/Foo.md");
  expect((await api.getPage("Foo"))?.id).toBe("pages/Replacement.md");
  const click = surface === "link" ? await writtenLink("Bar") : row;
  click.click();
  await settle();
  expect(router.route()).toMatchObject({ name: "Bar", path: "pages/Foo.md" });
  await edit(root, "Desired body", "pages/Foo.md", api);
  expect(await api.getPageByPath("pages/Replacement.md")).toEqual(replacement);
});


it("a matching physical tab still wins over a stale name tab", async () => {
  const { root, row, disk } = await fixture("Bar");
  const { setNavReuseTabs } = await import("./prefs/navSettings");
  setNavReuseTabs(true);
  const router = current();
  router.openInNewTab({ kind: "page", name: "Foo", pageKind: "page" }, false);
  await disk.current().write("pages/Foo.md", "title:: Bar\n\n- Desired body");
  await disk.current().write("pages/Replacement.md", "title:: Foo\n\n- Replacement body");
  router.openInNewTab({ kind: "page", name: "Bar", pageKind: "page", path: "pages/Foo.md" }, false);
  const exact = router.tabs().at(-1)!;
  await settle();
  row.click();
  await settle();
  expect(router.activeId()).toBe(exact.id);
  expect(root.textContent).toContain("Desired body");
});

it("All Pages opens pages/Collision.md and the colliding journal to their own files", async () => {
  const { root } = await fixture("Foo", {
    extra: [
      ["logseq/config.edn", '{:journal/page-title-format "yyyy-MM-dd Café"}\n'],
      ["journals/2026_11_09.md", "- November ninth\n"],
      ["journals/2026_11_09.org", "* November ninth duplicate\n"],
      ["pages/Collision.md", "title:: 2026-11-09 CAFÉ\n\n- Ordinary collision\n"],
      ["pages/2026-11-09 Café%2FChild.md", "- Journal-title child\n"],
    ],
  });
  const listHost = document.createElement("div");
  document.body.append(listHost);
  const dispose = render(() => <AllPages router={current()} />, listHost);
  cleanup.push(() => { dispose(); listHost.remove(); });
  await vi.waitFor(() => expect(listHost.querySelector('.all-pages-open[title="pages/Collision.md"]')).not.toBeNull());

  const showJournals = listHost.querySelector<HTMLInputElement>('.all-pages-journals input[type="checkbox"]')!;
  showJournals.click();
  await vi.waitFor(() => expect(listHost.querySelector('.all-pages-open[title="journals/2026_11_09.md"]')).not.toBeNull());

  const collisionRow = listHost.querySelector<HTMLButtonElement>('.all-pages-open[title="pages/Collision.md"]')!;
  collisionRow.click();
  await vi.waitFor(() => expect(root.textContent).toContain("Ordinary collision"));
  expect(current().route()).toMatchObject({ path: "pages/Collision.md" });
  expect(root.textContent).not.toContain("November ninth");

  const journalRow = listHost.querySelector<HTMLButtonElement>('.all-pages-open[title="journals/2026_11_09.md"]')!;
  journalRow.click();
  await vi.waitFor(() => expect(root.textContent).toContain("November ninth"));
  expect(current().route()).toMatchObject({ path: "journals/2026_11_09.md" });
  expect(root.textContent).not.toContain("Ordinary collision");
});

it("pathless page target for colliding title opens pages/Collision.md", async () => {
  const { root, api } = await fixture("Foo", {
    extra: [
      ["logseq/config.edn", '{:journal/page-title-format "yyyy-MM-dd Café"}\n'],
      ["journals/2026_11_09.md", "- November ninth\n"],
      ["journals/2026_11_09.org", "* November ninth duplicate\n"],
      ["pages/Collision.md", "title:: 2026-11-09 CAFÉ\n\n- Ordinary collision\n"],
      ["pages/2026-11-09 Café%2FChild.md", "- Journal-title child\n"],
    ],
  });
  current().openPageTarget(fromRow({ name: "2026-11-09 CAFÉ", pageKind: "page" }));
  await vi.waitFor(() => expect(root.textContent).toContain("Ordinary collision"));
  expect(current().route()).toMatchObject({ kind: "page", name: "2026-11-09 CAFÉ", pageKind: "page" });
  expect(loadedPage("2026-11-09 CAFÉ")?.id).toBe("pages/Collision.md");
  expect(root.textContent).not.toContain("November ninth");
  await edit(root, "Ordinary collision", "pages/Collision.md", api);
  expect((await api.getPageByPath("journals/2026_11_09.md"))?.blocks[0].raw).toBe("November ninth");
});

it("trailing-slash date page claims the day as a journal alternate in both window and Rust", async () => {
  const { root } = await fixture("Foo", {
    extra: [
      ["journals/2026_11_09.md", "- November ninth\n"],
      ["pages/Collision.md", "title:: Nov 9th, 2026/\n\n- Alternate day body\n"],
    ],
  });
  current().openPageTarget(fromRow({ name: "Nov 9th, 2026/", pageKind: "page" }));
  await vi.waitFor(() => expect(root.textContent).toContain("November ninth"));
  expect(root.textContent).not.toContain("Alternate day body");
});

it("namespace macro for colliding journal title lists its Child descendant", async () => {
  await fixture("Foo", {
    extra: [
      ["journals/2026_11_09.md", "- November ninth\n"],
      ["journals/2026_11_09.org", "* November ninth duplicate\n"],
      ["pages/Collision.md", "title:: Nov 9th, 2026/\n\n- Ordinary collision\n"],
      ["pages/Nov 9th, 2026%2FChild.md", "- Journal-title child\n"],
    ],
  });
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <InlineText text="{{namespace Nov 9th, 2026}}" />, host);
  cleanup.push(() => { dispose(); host.remove(); });
  await settle();
  expect(host.querySelector(".ns-macro-head .page-ref")?.textContent).toBe("Nov 9th, 2026");
  expect([...host.querySelectorAll(".ns-macro-tree .page-ref")].map(a => a.textContent)).toEqual(["Child"]);
});

// The search lists a referenced date that no file is named after; the names' owner knows it is the day.
it("lists a day once when its date is both typed and referenced", async () => {
  const { api } = await fixture("Foo");
  vi.spyOn(api, "runGraphSearch").mockResolvedValue({ rev: "0", answer: {
    hits: [{ entity: "page", page: { name: "2026-11-04", kind: "page", path: "", date_key: null }, score: 0,
      match_class: "exact", is_comment: false, display_text: "2026-11-04", evidence: [] }],
    diagnostics: [], explanation: { branches: [] }, has_more: { pages: false, blocks: false }, cancelled: false,
  } });
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <QuickSwitcher />, root);
  cleanup.push(() => { closeSwitcher(); dispose(); root.remove(); });
  openSwitcher({ mode: "pages" });
  const input = root.querySelector<HTMLInputElement>(".switcher-input") ?? document.querySelector<HTMLInputElement>(".switcher-input")!;
  input.value = "2026-11-04";
  input.dispatchEvent(new InputEvent("input", { bubbles: true }));
  const rows = () => [...document.querySelectorAll<HTMLElement>('.switcher-row[role="option"]')].map(row => row.textContent);
  await vi.waitFor(() => expect(rows().join()).toContain(title));
  await new Promise(resolve => setTimeout(resolve, 300));
  expect(rows()).toHaveLength(1);
  input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  expect(current().route()).toMatchObject({ kind: "page", name: title, path: journal });
});
