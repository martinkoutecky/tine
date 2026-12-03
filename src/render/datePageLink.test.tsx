import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../backend";
import { refreshPageIndex, resetPageIndex } from "../pageIndex";
import { layoutPaneIds, layoutRoot, paneRouter, resetPaneLayoutToSingle, splitPane } from "../navigation/panes";
import { open } from "../navigation";
import { InlineText, PageRef } from "./inline";
import { itemKind } from "../favoritesLayout";
import type { PageInventoryEntry } from "../types";
import { PageView } from "../components/Page";
import { ensurePageLoaded, flushPage, node, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { setGraphMeta } from "../graphSession";
import type { GraphMeta, PageRead } from "../types";
import { loadBrowserCore } from "../browserCore";
import { setJournalFormats } from "../journal";
import { RightSidebar } from "../components/RightSidebar";
import { applySidebarSession, closeContextMenu, contextMenu, openPageInSidebar } from "../ui";
import { ContextMenu } from "../components/ContextMenu";
import { TabBar } from "../components/TabBar";
import { setNavReuseTabs } from "../navSettings";
import { PaneContext } from "../paneContext";
import { editingId, endEdit } from "../editorController";
import { maybeEditorIn } from "../tests/editorDriver";
import { bindTestHost } from "../document/host/wiring.test.support";

afterEach(() => {
  endEdit("graph-switch");
  closeContextMenu();
  applySidebarSession({ right: false, items: [] });
  setJournalFormats(null, null);
  setGraphMeta(null);
  resetPageIndex();
  resetStore();
  vi.restoreAllMocks();
  document.body.replaceChildren();
});

const november = { name: "Nov 2nd, 2026", pageKind: "journal", path: "journals/2026_11_02.md" } as const;
const sourceRoute = { kind: "page", name: "Source", pageKind: "page", path: "pages/Source.md" } as const;

async function publishLinkFixtures() {
  const { BrowserGraph } = await loadBrowserCore();
  const graph = new BrowserGraph(
    [november.path, "pages/Real.md"],
    [new TextEncoder().encode("alias:: Launch Day\n\n- Journal"), new TextEncoder().encode("alias:: Nick\n\n- Page")],
  );
  try {
    vi.spyOn(backend(), "pageInventory").mockResolvedValue({ ...JSON.parse(graph.page_inventory_json()), rev: "1" });
    await refreshPageIndex();
  } finally { graph.free(); }
}

it.each(
  ["2026-11-02", "2026_11_02", "Launch Day"].flatMap(name =>
    (["click", "menu"] as const).map(method => ({ name, method }))),
)("opens the written $name by $method without reusing the journal's exact-path tab", async ({ name, method }) => {
  await publishLinkFixtures();
  setNavReuseTabs(true);
  resetPaneLayoutToSingle({ tabs: [
    { history: [sourceRoute], pos: 0, pinned: false },
    { history: [{ kind: "page", ...november }], pos: 0, pinned: false },
  ], activeIndex: 0 });
  const router = paneRouter("main");
  const [source, journal] = router.tabs();
  const host = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <><PageRef name={name} /><ContextMenu /></>, host);
  try {
    const link = host.querySelector("a")!;
    if (method === "menu") {
      link.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2 }));
      document.querySelector<HTMLButtonElement>('[data-page-action-id="open"]')!.click();
    } else link.click();
    expect(router.activeId()).toBe(source.id);
    expect(router.route()).toEqual({ kind: "page", name, pageKind: "journal" });
    expect(router.tabRoute(journal)).toEqual({ kind: "page", ...november });
  } finally { dispose(); }
});

it.each(
  ["2026-02-11", "2026_02_11", "Feb 11th, 2026"].flatMap(name =>
    (["page", "journal"] as const).flatMap(kind =>
      (["click", "menu"] as const).map(method => ({ name, kind, method })))),
)("keeps the written dated alias $name to its $kind owner by $method", async ({ name, kind, method }) => {
  const { BrowserGraph } = await loadBrowserCore();
  const path = kind === "journal" ? november.path : "pages/Owner.md";
  const graph = new BrowserGraph([path], [new TextEncoder().encode("alias:: 2026_02_11\n\n- Alias owner")]);
  const owner = JSON.parse(graph.get_page_by_path_json(path)).page as PageRead;
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ ...JSON.parse(graph.page_inventory_json()), rev: "1" });
  await refreshPageIndex();
  setNavReuseTabs(true);
  resetPaneLayoutToSingle({ tabs: [
    { history: [sourceRoute], pos: 0, pinned: false },
    { history: [{ kind: "page", name: owner.name, pageKind: kind, path }], pos: 0, pinned: false },
  ], activeIndex: 0 });
  const router = paneRouter("main");
  const [source, ownerTab] = router.tabs();
  const host = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <><PageRef name={name} /><ContextMenu /></>, host);
  try {
    const link = host.querySelector("a")!;
    if (method === "menu") {
      link.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2 }));
      document.querySelector<HTMLButtonElement>('[data-page-action-id="open"]')!.click();
    } else link.click();
    expect(router.activeId()).toBe(source.id);
    expect(router.route()).toEqual({ kind: "page", name, pageKind: kind });
    expect(router.tabRoute(ownerTab)).toMatchObject({ path });
  } finally { dispose(); graph.free(); }
});

it("does not reuse a journal tab for a link whose written day differs from its displayed day", async () => {
  const { BrowserGraph } = await loadBrowserCore();
  const title = "yyyy-MM-dd";
  const file = "yyyy-dd-MM";
  const written = "2026-11-02";
  const graph = new BrowserGraph(
    ["logseq/config.edn", november.path, "pages/February.md"],
    [`{:journal/page-title-format "${title}" :journal/file-name-format "${file}"}`,
      "- November", "alias:: 2026_02_11\n\n- February"].map(text => new TextEncoder().encode(text)),
  );
  setJournalFormats(title, file);
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ ...JSON.parse(graph.page_inventory_json()), rev: "1" });
  await refreshPageIndex();
  setNavReuseTabs(true);
  resetPaneLayoutToSingle({ tabs: [
    { history: [sourceRoute], pos: 0, pinned: false },
    { history: [{ kind: "page", ...november, name: written }], pos: 0, pinned: false },
  ], activeIndex: 0 });
  const router = paneRouter("main");
  const source = router.activeId();
  const host = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <PageRef name={written} />, host);
  try {
    host.querySelector("a")!.click();
    expect(router.activeId()).toBe(source);
    expect(router.route()).toEqual({ kind: "page", name: written, pageKind: "journal" });
  } finally { dispose(); graph.free(); }
});

it.each(["Nick", "Launch Day", "2026_11_02"])("labels a background tab with the written %s before reading it", async name => {
  await publishLinkFixtures();
  resetPaneLayoutToSingle({ tabs: [{ history: [sourceRoute], pos: 0, pinned: false }], activeIndex: 0 });
  const router = paneRouter("main");
  const source = router.activeId();
  const host = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <><TabBar router={router} /><PageRef name={name} /></>, host);
  try {
    host.querySelector("a.page-ref")!.dispatchEvent(new MouseEvent("auxclick", { bubbles: true, cancelable: true, button: 1 }));
    expect(router.activeId()).toBe(source);
    const background = router.tabs().find(tab => tab.id !== source)!;
    expect(router.tabRoute(background)).toMatchObject({ name });
    expect(host.querySelector(`[data-tab-id="${background.id}"] .tab-title`)?.textContent).toBe(name);
  } finally { dispose(); }
});

it.each([{}, { tag: true }, { alias: "A label" }])("offers Rename page for a written journal alias (%j)", async (props) => {
  await publishLinkFixtures();
  const host = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <><PageRef name="Launch Day" {...props} /><ContextMenu /></>, host);
  try {
    host.querySelector("a")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2 }));
    expect(document.querySelector('[data-page-action-id="rename-page"]')?.textContent).toBe("Rename page…");
    expect(contextMenu()).toMatchObject({ name: "Launch Day" });
  } finally { dispose(); }
});

it.each([
  "Open", "Open in sidebar", "Open in new tab", "labeled ref", "tag",
  "router", "in-page block", "foreground tab", "new pane", "existing pane", "sidebar",
  "date before inventory",
] as const)("reads the written journal through %s", async entry => {
  const cold = entry === "date before inventory";
  const path = cold ? november.path : "journals/Launch Day.md";
  const name = cold ? "2026-11-02" : "Launch Day";
  const { BrowserGraph } = await loadBrowserCore();
  const graph = new BrowserGraph([path], [new TextEncoder().encode("- Journal to edit")], '{"editable":true}');
  const read = vi.spyOn(backend(), "getPage").mockImplementation(async (written, kind) =>
    JSON.parse(graph.get_page_json(written, kind === "journal")) as PageRead | null);
  vi.spyOn(backend(), "getBacklinks").mockResolvedValue([]);
  vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue([]);
  if (!cold) {
    vi.spyOn(backend(), "pageInventory").mockResolvedValue({ ...JSON.parse(graph.page_inventory_json()), rev: "1" });
    await refreshPageIndex();
  }
  resetPaneLayoutToSingle({ tabs: [{ history: [sourceRoute], pos: 0, pinned: false }], activeIndex: 0 });
  const router = paneRouter("main");
  const target = { name, pageKind: "page" } as const;
  const host = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <><PageRef name={name} tag={entry === "tag"} alias={entry === "labeled ref" ? "Label" : undefined} /><ContextMenu /></>, host);
  const link = host.querySelector("a")!;
  const menuId = { Open: "open", "Open in sidebar": "open-sidebar", "Open in new tab": "open-new-tab" } as const;
  let destination = "main";
  let disposePage: (() => void) | undefined;
  try {
    if (entry in menuId) {
      link.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2 }));
      document.querySelector<HTMLButtonElement>(`[data-page-action-id="${menuId[entry as keyof typeof menuId]}"]`)!.click();
      if (entry === "Open in new tab") router.setActiveTab(router.tabs().at(-1)!.id);
    } else if (entry === "tag" || entry === "labeled ref") link.click();
    else if (entry === "sidebar") openPageInSidebar(target);
    else if (entry === "foreground tab") open(target, "tab");
    else if (entry === "in-page block") open({ ...target, block: "target" }, "here", { show: "in-page" });
    else if (entry === "existing pane" || entry === "new pane") {
      if (entry === "existing pane") splitPane("main", "row", { focusNew: false });
      open(target, "pane");
      destination = layoutPaneIds(layoutRoot()).find(id => id !== "main")!;
    } else router.openPageTarget(target);
    const pane = paneRouter(destination);
    const sidebar = entry === "sidebar" || entry === "Open in sidebar";
    const content = document.body.appendChild(document.createElement("div"));
    disposePage = render(() => sidebar ? <RightSidebar />
      : <PaneContext.Provider value={{ paneId: destination, router: pane }}><PageView /></PaneContext.Provider>, content);
    const block = await vi.waitFor(() => {
      expect(read).toHaveBeenCalledWith(name, "journal");
      const body = content.querySelector<HTMLElement>(".block-content");
      expect(body?.textContent).toContain("Journal to edit");
      return body!;
    });
    expect(read.mock.calls.filter(([written]) => written === name)).toEqual([[name, "journal"]]);
    if (["Open", "Open in sidebar", "Open in new tab", "labeled ref", "tag"].includes(entry)) {
      const submit = vi.spyOn(backend(), "pageSubmit");
      await bindTestHost();
      block.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
      block.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, cancelable: true, button: 0 }));
      block.click();
      const editor = await vi.waitFor(() => {
        const editor = maybeEditorIn(content);
        expect(editor).not.toBeNull();
        return editor!;
      });
      expect(editor.isReadOnly()).toBe(false);
      const id = editor.blockId!;
      editor.input("Journal edited");
      editor.reportBlur();
      expect(node(id)?.raw).toBe("Journal edited");
      expect(await flushPage(name)).toBe(true);
      expect(submit.mock.calls.map(([, , key, dto]) => [key, dto.kind, dto.blocks[0]?.raw]))
        .toEqual([[path, "journal", "Journal edited"]]);
    }
  } finally { disposePage?.(); dispose(); graph.free(); }
});

it.each(["here", "sidebar"] as const)("offers a typing caret after a named read confirms absence in %s", async where => {
  const name = "New note";
  const read = vi.spyOn(backend(), "getPage").mockResolvedValue(null);
  resetPaneLayoutToSingle();
  open({ name, pageKind: "page" }, where);
  const host = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => where === "here" ? <PageView /> : <RightSidebar />, host);
  try {
    const trailing = await vi.waitFor(() => {
      expect(read).toHaveBeenCalledWith(name, "page");
      const trailing = host.querySelector<HTMLButtonElement>(".page-trailing-block-target");
      expect(trailing).not.toBeNull();
      return trailing!;
    });
    trailing.click();
    await vi.waitFor(() => expect(node(editingId()!)?.page).toBe(name));
  } finally { dispose(); }
});

it("previews the journal a written name reads when only a journal file owns it", async () => {
  const path = "journals/Launch Window.md";
  const { BrowserGraph } = await loadBrowserCore();
  const graph = new BrowserGraph([path], [new TextEncoder().encode("- Journal preview body")]);
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ ...JSON.parse(graph.page_inventory_json()), rev: "1" });
  await refreshPageIndex();
  const read = vi.spyOn(backend(), "getPage").mockImplementation(async (written, kind) =>
    JSON.parse(graph.get_page_json(written, kind === "journal")) as PageRead | null);
  const host = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <PageRef name="Launch Window" />, host);
  try {
    const link = host.querySelector("a")!;
    link.dispatchEvent(new PointerEvent("pointerenter", { bubbles: false, pointerType: "mouse", isPrimary: true }));
    link.dispatchEvent(new MouseEvent("mouseenter", { bubbles: false }));
    await vi.waitFor(() => {
      expect(document.body.querySelector(".peek-popup")?.textContent).toContain("Journal preview body");
    }, { timeout: 5000 });
    expect(read).toHaveBeenCalledWith("Launch Window", "journal");
  } finally { dispose(); graph.free(); }
});

it("GH #959: inline and list page references share bracket visibility while aliases and tags keep their labels", () => {
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <><PageRef name="Target" /><PageRef name="Target" alias="Custom label" /><PageRef name="Target" tag /></>, host);
  try {
    const labels = () => [...host.querySelectorAll("a")].map(link => link.textContent);
    setGraphMeta({ show_brackets: true } as GraphMeta);
    expect(labels()).toEqual(["[[Target]]", "Custom label", "#Target"]);
    setGraphMeta({ show_brackets: false } as GraphMeta);
    expect(labels()).toEqual(["Target", "Custom label", "#Target"]);
  } finally { dispose(); }
});

it.each([
  ["Oct 26th, 2026", false, "page"],
  ["2026-10-26", false, "page"],
  ["Oct 26th, 2026", true, "journal"],
  ["2026-10-26", true, "journal"],
] as const)("clicking [[%s]] on a routed page (journal exists: %s) opens %s", async (name, journal, expected) => {
  // The backend's link answer (`WholeGraph::link_target`, CM step 2): a date
  // spelling opens that day's journal when its file exists, even over an
  // ordinary page claiming the same spelling; the window routes by it.
  const entries: PageInventoryEntry[] = [{
    key: name.toLowerCase(), name, is_journal: false, day: null,
    target: { kind: "existing", id: "pages/imported.md", others: [] },
    ...(journal ? { link: { name: "Oct 26th, 2026", kind: "journal" as const } } : {}),
  }];
  if (journal) entries.push({
    key: "oct 26th, 2026", name: "Oct 26th, 2026", is_journal: true, day: 20261026,
    target: { kind: "existing", id: "journals/2026_10_26.md", others: [] },
  });
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ rev: "1", entries });
  await refreshPageIndex();
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name: "Source", pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
  const router = paneRouter("main");
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <InlineText text={`[[${name}]]`} />, host);
  try {
    host.querySelector<HTMLElement>(".page-ref")!.click();
    expect(router.route()).toMatchObject({ kind: "page", name, pageKind: expected });
    expect(host.querySelector(".page-ref")!.hasAttribute("data-missing-page")).toBe(false);
    expect(itemKind(name)).toBe(expected);
  } finally { dispose(); }
});

it("a link in a loaded routed page displays the existing date page's content", async () => {
  const name = "Oct 26th, 2026";
  const source = { id: "pages/Source.md", name: "Source", title: "Source", kind: "page" as const, pre_block: null,
    blocks: [{ id: "source-link", raw: `[[${name}]]`, collapsed: false, children: [] }] };
  const target = { ...source, id: "pages/imported.md", name, title: name,
    blocks: [{ id: "target-content", raw: "Imported date page content", collapsed: false, children: [] }] };
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ rev: "1", entries: [
    { key: name.toLowerCase(), name, is_journal: false, day: null, target: { kind: "existing", id: target.id, others: [] } },
  ] });
  await refreshPageIndex();
  vi.spyOn(backend(), "getPage").mockImplementation(async (requested, kind) => requested === "Source" ? source : kind === "page" ? target : null);
  vi.spyOn(backend(), "getPageByPath").mockImplementation(async path => path === source.id ? source : target);
  vi.spyOn(backend(), "taggedPages").mockResolvedValue({ anchor: "page", pages: [], total: 0, exceeded: false, diagnostics: [], report: { supported: true, ran: [], ignored: [] } });
  loadSingle(source);
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name: "Source", pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <PageView />, host);
  try {
    await vi.waitFor(() => expect(host.textContent).toContain(name));
    const link = host.querySelector<HTMLElement>(".page-ref")!;
    const missing = link.hasAttribute("data-missing-page");
    link.click();
    await vi.waitFor(() => expect(host.textContent).toContain("Imported date page content"));
    expect(missing).toBe(false);
    expect(paneRouter("main").route()).toMatchObject({ name, pageKind: "page" });
  } finally { dispose(); }
});

it.each([
  { title: "yyyy-MM-dd", file: "yyyy-dd-MM", journal: "2026_11_02", alias: "2026_02_11", written: "2026-11-02", shown: "2026-11-02" },
  { title: "yy-MM-dd", file: "yyyy_MM_dd", journal: "1926_11_02", alias: "2026_11_02", written: "2026_11_02", shown: "26-11-02" },
  { title: "yyyy-MM", file: "yyyy_MM_dd", journal: "2026_11_02", alias: "2026_11_03", written: "2026_11_03", shown: "2026-11" },
])("loads written dates and adopts Rust's titles in both surfaces with $title", async ({ title, file, journal, alias, written, shown }) => {
  const { BrowserGraph } = await loadBrowserCore();
  setJournalFormats(title, file);
  const journalPath = `journals/${journal}.md`;
  const ownerPath = "pages/Owner.md";
  const files = {
    "logseq/config.edn": `{:journal/page-title-format "${title}" :journal/file-name-format "${file}"}\n`,
    [journalPath]: "- Journal fixture body\n",
    [ownerPath]: `alias:: ${alias}\n\n- Alias owner body\n`,
    "pages/Source.md": `- [[${journal}]]\n- [[${written}]]\n`,
  };
  const graph = new BrowserGraph(Object.keys(files), Object.values(files).map(text => new TextEncoder().encode(text)));
  const read = (name: string, kind: "page" | "journal") => JSON.parse(graph.get_page_json(name, kind === "journal")) as PageRead | null;
  const readPath = (path: string) => JSON.parse(graph.get_page_by_path_json(path)).page as PageRead | null;
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ ...JSON.parse(graph.page_inventory_json()), rev: "1" });
  await refreshPageIndex();
  const getPage = vi.spyOn(backend(), "getPage").mockImplementation(async (name, kind) => read(name, kind));
  const getExactPage = vi.spyOn(backend(), "getPageByPath").mockImplementation(async path => readPath(path));
  vi.spyOn(backend(), "getBacklinks").mockResolvedValue([]);
  vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue([]);
  loadSingle(read("Source", "page")!);
  expect(ensurePageLoaded(readPath(journalPath)!)).toBeNull();
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name: "Source", pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
  const host = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <><PageView /><RightSidebar /></>, host);
  const activate = async (name: string, shiftKey = false) => {
    const selector = `.page-blocks a.page-ref[data-ref="${name}"]`;
    await vi.waitFor(() => expect(host.querySelector(selector)).not.toBeNull());
    host.querySelector(selector)!.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey }));
  };
  try {
    await activate(written, true);
    await vi.waitFor(() => expect(host.querySelector(".rs-item-body")?.textContent).toContain("Alias owner body"));
    expect(host.querySelector(".rs-item-title")?.textContent).toBe("Owner");
    expect(getPage.mock.calls.filter(([name]) => name === written)).toHaveLength(1);
    await activate(journal);
    await vi.waitFor(() => expect(host.querySelector(".page-blocks")?.textContent).toContain("Journal fixture body"));
    expect(paneRouter("main").route()).toMatchObject({ name: shown, pageKind: "journal", path: journalPath });
    expect(getPage.mock.calls.filter(([name]) => name === journal)).toHaveLength(1);
    expect(getExactPage).not.toHaveBeenCalled();
  } finally {
    dispose();
    graph.free();
  }
});
