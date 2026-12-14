import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createRoot } from "solid-js";
import { render } from "solid-js/web";
import { PaneTree } from "./App";
import { backend } from "./backend";
import { invalidateBinding } from "./binding";
import { RightSidebar } from "./components/RightSidebar";
import { Sidebar } from "./components/Sidebar";
import { bindHost, flushPage, loadRoutedPage, node, pageByName, resetStore, setRaw } from "./document";
import { forgetPage } from "./document/workingSet";
import { applyConfigDerivedState } from "./graph";
import { graphIdentity, graphReads, graphStoreReads } from "./graphForwards";
import { setGraphMeta } from "./graphSession";
import { openMockGraph } from "./mockGraph";
import { mockPageHost } from "./mockPageHost";
import { applyNameDelta, installNameIndex, resolveName } from "./nameIndex";
import { current, layoutRoot, resetPaneLayoutToSingle } from "./navigation";
import { refreshPageIndex, resetPageIndex } from "./pageIndex";
import { ContextMenu } from "./render/ContextMenu";
import { EmbedMacro } from "./render/EmbedMacro";
import { NameIndex } from "./render/wasm/lsdoc_wasm";
import { written } from "./routeTypes";
import { editorIn } from "./tests/editorDriver";
import { pointerClick } from "./tests/openingClickCases";
import { applySidebarSession, contextMenu, isFavorite, resetLeftSidebarSections, seedFavorites, setContextMenu, toggleFavorite } from "./ui";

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
  applySidebarSession({ right: false, items: [] });
  resetStore();
  setGraphMeta(null);
  await settle();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

async function fixture(text: string, options: { absent?: boolean; crossed?: boolean; cold?: boolean } = {}) {
  const api = backend();
  const names = [text, "Keep Spelling"];
  const settings = options.crossed ? ':journal/page-title-format "yyyy_dd_MM" :journal/file-name-format "yyyy_MM_dd"' : "";
  const original = `{:favorites ${JSON.stringify(names)} ${settings}}\n`;
  const files = new Map([
    [config, original], ["pages/Start.md", "- Start body"], ["pages/Foo.md", "- Old body"],
    ["pages/Owner.md", "alias:: Al, Briefing, [[2026-11-07]]\n\n- Owner body"], ["journals/Briefing.md", "- Briefing body"],
  ]);
  if (!options.absent) files.set(journal, "alias:: Journal Alias\n\n- Journal body");
  if (options.crossed) files.set("journals/2026_04_11.md", "- April body");
  const disk = openMockGraph(files);
  const host = mockPageHost(disk, () => "Refused");
  const stop = await host.onPageMail(mail => receive(mail));
  cleanup.push(() => { stop(); disk.current().retire(); });
  for (const [key, fn] of Object.entries({ ...graphReads(disk.read), ...graphStoreReads(disk.read) })) {
    vi.spyOn(api as any, key).mockImplementation(fn as never);
  }
  for (const key of ["pageWindowReloaded", "pageOpen", "pageSubmit", "pageMove", "pageDiscard",
    "pageClose", "pageDelete", "pageDeleteFile", "pageWait", "pageSaveNow", "pageOwed"] as const) {
    vi.spyOn(api, key).mockImplementation(host[key] as never);
  }
  vi.spyOn(api, "onPageMail").mockImplementation(async cb => { receive = cb; return () => {}; });
  vi.spyOn(api, "graphBindingGeneration").mockReturnValue(1);
  vi.spyOn(api, "saveSession").mockResolvedValue();
  vi.spyOn(api, "setAppString").mockResolvedValue();
  const saved = vi.spyOn(api, "setFavorites").mockResolvedValue();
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
  expect(pageByName(page)?.id).toBe(path);
  pointerClick(block.querySelector(".block-content")!);
  const editor = await vi.waitFor(() => editorIn(root, id));
  editor.input("Edited here", undefined, { inputType: "insertText", data: "Edited here" });
  editor.keydown({ key: "Escape", bubbles: true, cancelable: true });
  await vi.waitFor(() => expect(node(id)?.raw).toBe("Edited here"));
  expect(await flushPage(page)).toBe(true);
  expect((await api.getPageByPath(path))?.blocks[0].raw).toBe("Edited here");
}

it("carries the selected file's day through Wasm and the requested day for a proposal", async () => {
  const { api } = await fixture("Foo");
  const index = new NameIndex(1n);
  cleanup.push(() => index.free());
  expect(index.resolve_written("Foo")).toBeUndefined();
  expect(index.load(await api.nameSnapshot!())).toBe(1);
  expect(index.resolve_written("Journal Alias")).toEqual(["day:20261104", true, journal, title, "journal", 20261104]);
  expect(index.resolve_written("Briefing")).toEqual(["page:briefing", true, "journals/Briefing.md", "Briefing", "journal", null]);
  expect(index.resolve_written("2026-11-07")).toEqual(["page:owner", true, "pages/Owner.md", "Owner", "page", null]);
  expect(written("2026-11-08")?.target).toMatchObject({ day: 20261108, path: "journals/2026_11_08.md", proposed: true });
  expect(written("Missing")?.target).toEqual({ name: "Missing", pageKind: "page" });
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
  expect(written("2026_04_11")).toBeUndefined();
  row.click();
  await settle();
  expect(current().route()).toMatchObject({ path: journal });
});

async function moveAndReuse({ disk, api }: Awaited<ReturnType<typeof fixture>>) {
  await disk.current().write("pages/Moved.md", "title:: Foo\n\n- REAL BODY");
  await disk.current().write("pages/Foo.md", "title:: Bar\n\n- OTHER BODY");
  await refreshPageIndex();
  const { binding, sequence } = JSON.parse(await api.nameSnapshot!());
  applyNameDelta(JSON.stringify({ binding, from: sequence - 1, to: sequence, edits: null }));
  await settle();
  expect(resolveName("Foo", "page")).toMatchObject({ id: "pages/Moved.md" });
}

it.each([["auxclick", { button: 1 }], ["click", { ctrlKey: true }], ["click", { metaKey: true }]] as const)(
  "opens a background Favorite at activation after path reuse via %s %j", async (event, init) => {
    const graph = await fixture("Foo");
    const { api, root, row, follow, saved } = graph;
    row.dispatchEvent(new MouseEvent(event, { bubbles: true, ...init }));
    await settle();
    expect.soft(api.getPage).not.toHaveBeenCalled();
    expect(vi.mocked(api.getPageByPath).mock.calls.map(([path]) => path)).not.toContain("pages/Foo.md");
    expect(current().route()).toMatchObject({ name: "Start" });
    await moveAndReuse(graph);
    current().setActiveTab(current().tabs().at(-1)!.id);
    await settle();
    expect.soft(follow).not.toHaveBeenCalled();
    expect.soft(root.textContent).not.toContain("OTHER BODY");
    await edit(root, "REAL BODY", "pages/Moved.md", api);
    expect((await api.getPageByPath("pages/Foo.md"))?.blocks[0].raw).toBe("OTHER BODY");
    expect(saved).not.toHaveBeenCalled();
  });

it("uses the window's alias owner for a background Favorite while new claims are delayed", async () => {
  const { disk, row, root, api } = await fixture("Al");
  await disk.current().write("pages/Owner.md", "- Owner body");
  await disk.current().write("pages/Al.md", "- New Al body");
  expect(written("Al")?.target).toMatchObject({ path: "pages/Owner.md" });
  row.dispatchEvent(new MouseEvent("auxclick", { bubbles: true, button: 1 }));
  await settle();
  current().setActiveTab(current().tabs().at(-1)!.id);
  await settle();
  expect(root.textContent).not.toContain("New Al body");
  await edit(root, "Owner body", "pages/Owner.md", api);
});

it("keeps the already loaded Favorite in the other pane after path reuse", async () => {
  const graph = await fixture("Foo");
  graph.row.dispatchEvent(new MouseEvent("click", { bubbles: true, altKey: true }));
  await settle();
  expect(graph.api.getPage).toHaveBeenCalledWith("Foo");
  expect(graph.root.textContent).toContain("Old body");
  await moveAndReuse(graph);
  expect(graph.root.textContent).toContain("Old body");
  expect(graph.root.textContent).not.toContain("OTHER BODY");
  expect(graph.follow).not.toHaveBeenCalled();
});

it.each([true, false])("embeds Foo across path reuse, mounted before move %s", async early => {
  const graph = await fixture("Keep Spelling");
  const existing = early ? await embed("Foo") : undefined;
  await moveAndReuse(graph);
  const source = existing ?? await embed("Foo");
  expect(source.textContent).not.toContain("OTHER BODY");
  if (early) expect(source.textContent).toContain("Old body");
  else {
    await edit(source, "REAL BODY", "pages/Moved.md", graph.api);
    expect((await graph.api.getPageByPath("pages/Foo.md"))?.blocks[0].raw).toBe("OTHER BODY");
  }
  expect(graph.follow).not.toHaveBeenCalled();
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

it.each([false, true])("keeps typed miss handling after Al disappears, fresh claims %s", async fresh => {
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
  expect(current().route()).toMatchObject({ name: "Owner" });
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
    expect(isFavorite(menu.name, menu.pageKind)).toBe(true);
    document.querySelector<HTMLElement>('[data-page-action-id="favorite-toggle"]')!.click();
    await settle();
    expect(saved.mock.calls.map(([names]) => names)).toEqual([["Keep Spelling"]]);
    toggleFavorite(text, menu.pageKind);
    await settle();
    expect(saved.mock.calls[1][0]).toEqual(["Keep Spelling", text]);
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
