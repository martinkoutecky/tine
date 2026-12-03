import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../backend";
import { refreshPageIndex, resetPageIndex } from "../pageIndex";
import { paneRouter, resetPaneLayoutToSingle } from "../navigation/panes";
import { InlineText, PageRef } from "./inline";
import { itemKind } from "../favoritesLayout";
import type { PageInventoryEntry } from "../types";
import { PageView } from "../components/Page";
import { ensurePageLoaded, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { setGraphMeta } from "../graphSession";
import type { GraphMeta, PageRead } from "../types";
import { loadBrowserCore } from "../browserCore";
import { setJournalFormats } from "../journal";
import { RightSidebar } from "../components/RightSidebar";
import { applySidebarSession } from "../ui";

afterEach(() => {
  applySidebarSession({ right: false, items: [] });
  setJournalFormats(null, null);
  setGraphMeta(null);
  resetPageIndex();
  resetStore();
  vi.restoreAllMocks();
  document.body.replaceChildren();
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
