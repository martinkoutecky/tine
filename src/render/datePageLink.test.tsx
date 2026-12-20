import { mockBackend } from "../interface/mock";
import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { refreshPageIndex, resetPageIndex } from "../pageIndex";
import { paneRouter, resetPaneLayoutToSingle } from "../navigation/panes";
import { InlineText, PageRef } from "./inline";
import { itemKind } from "../favoritesLayout";
import type { PageInventoryEntryWire } from "../ipc.gen";
import { PageView } from "../components/Page";
import { resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { setGraphMeta } from "../graphSession";
import type { GraphMeta } from "../types";

afterEach(() => { setGraphMeta(null); resetPageIndex(); resetStore(); vi.restoreAllMocks(); document.body.replaceChildren(); });

it("GH #959: inline and list page references share bracket visibility while aliases and tags keep their labels", () => {
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <><PageRef origin="written" name="Target" /><PageRef origin="written" name="Target" alias="Custom label" /><PageRef origin="written" name="Target" tag /></>, host);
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
  const title = journal ? "Oct 26th, 2026" : name;
  const read = vi.spyOn(backend(), "getPage").mockResolvedValue({
    name: title, title, kind: expected, pre_block: null, blocks: [],
    id: journal ? "journals/2026_10_26.md" : "pages/imported.md",
  });
  const entries: PageInventoryEntryWire[] = [{
    key: name.toLowerCase(), name, is_journal: false, day: null,
    target: { kind: "existing", id: "pages/imported.md", others: [] },
    ...(journal ? { link: { name: "Oct 26th, 2026", kind: "journal" as const } } : {}),
  }];
  if (journal) entries.push({
    key: "oct 26th, 2026", name: "Oct 26th, 2026", is_journal: true, day: 20261026,
    target: { kind: "existing", id: "journals/2026_10_26.md", others: [] },
  });
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ rev: "1", answer: { unreadable: [], entries } });
  await refreshPageIndex();
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name: "Source", pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
  const router = paneRouter("main");
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <InlineText text={`[[${name}]]`} />, host);
  try {
    host.querySelector<HTMLElement>(".page-ref")!.click();
    await vi.waitFor(() => expect(router.route()).toMatchObject({
      kind: "page", name: journal ? "Oct 26th, 2026" : name, pageKind: expected,
      path: journal ? "journals/2026_10_26.md" : "pages/imported.md",
    }));
    expect(read).toHaveBeenCalledWith(name);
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
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ rev: "1", answer: { unreadable: [], entries: [
    { key: name.toLowerCase(), name, is_journal: false, day: null, target: { kind: "existing", id: target.id, others: [] } },
  ] } });
  await refreshPageIndex();
  vi.spyOn(backend(), "getPage").mockImplementation(async (requested, kind) => requested === "Source" ? source : requested === name && kind === undefined ? target : null);
  vi.spyOn(backend(), "getPageByPath").mockImplementation(async path => path === source.id ? source : target);
  vi.spyOn(backend(), "taggedPages").mockResolvedValue({ rev: "0", answer: { anchor: "page", pages: [], total: 0, exceeded: false, diagnostics: [], report: { supported: true, ran: [], ignored: [] } } });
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
  ["Oct 26th, 2026", false], ["2026-10-26", false],
  ["Oct 26th, 2026", true], ["2026-10-26", true],
] as const)("follows the host day on an imported title %s with a journal file %s", async (name, journal) => {
  const graph = mockBackend({ files: {
    "pages/imported.md": `title:: ${name}\n\n- Imported`,
    ...(journal ? { "journals/2026_10_26.md": "- Journal" } : {}),
  } });
  await graph.loadGraph("");
  const read = vi.spyOn(backend(), "getPage").mockImplementation(graph.getPage);
  vi.spyOn(backend(), "pageInventory").mockImplementation(graph.pageInventory);
  await refreshPageIndex();
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <InlineText text={`[[${name}]]`} />, host);
  try {
    host.querySelector<HTMLElement>(".page-ref")!.click();
    await vi.waitFor(() => expect(paneRouter("main").route()).toMatchObject({
      kind: "page", name: "Oct 26th, 2026", pageKind: "journal",
      path: journal ? "journals/2026_10_26.md" : "pages/imported.md",
    }));
    expect(read).toHaveBeenCalledWith(name);
  } finally { dispose(); }
});
