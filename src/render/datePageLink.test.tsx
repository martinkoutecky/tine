import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../backend";
import { refreshPageIndex, resetPageIndex } from "../pageIndex";
import { paneRouter, resetPaneLayoutToSingle } from "../navigation/panes";
import { InlineText, PageRef } from "./inline";
import { itemKind } from "../favoritesLayout";
import type { PageInventoryEntry } from "../types";
import { PageView } from "../components/Page";
import { RightSidebar } from "../components/RightSidebar";
import { resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { setGraphMeta } from "../graphSession";
import type { GraphMeta } from "../types";
import { setJournalFormats } from "../journal";
import { applySidebarSession } from "../ui";

afterEach(() => { applySidebarSession({ right: false, items: [] }); setJournalFormats(null, null); setGraphMeta(null); resetPageIndex(); resetStore(); vi.restoreAllMocks(); document.body.replaceChildren(); });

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
    expect(router.route()).toMatchObject({ kind: "page", name: journal ? "Oct 26th, 2026" : name, pageKind: expected });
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

it("a journal alias opens its declaring file when its short title names another day", async () => {
  const name = "26-11-02";
  const currentDay = { id: "journals/2026_11_02.md", name, title: name, kind: "journal" as const, pre_block: null,
    blocks: [{ id: "other-day-content", raw: "Other day's body", collapsed: false, children: [] }] };
  const owner = { ...currentDay, id: "journals/1926_11_02.md",
    blocks: [{ id: "alias-content", raw: "Declaring file body", collapsed: false, children: [] }] };
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ rev: "1", entries: [
    { key: name, name, is_journal: true, day: 19261102, target: { kind: "existing", id: owner.id, others: [currentDay.id] },
      link: { name, kind: "journal", path: currentDay.id } },
    { key: "shortcut", name: "Shortcut", is_journal: false, day: null, target: { kind: "alias", owners: [owner.id] },
      link: { name, kind: "journal", path: owner.id } },
  ] });
  await refreshPageIndex();
  vi.spyOn(backend(), "getPage").mockResolvedValue(currentDay);
  vi.spyOn(backend(), "getPageByPath").mockImplementation(async path => path === owner.id ? owner : currentDay);
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name, pageKind: "journal", path: currentDay.id }], pos: 0, pinned: false }], activeIndex: 0 });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <><PageRef name="Shortcut" /><PageView /></>, host);
  try {
    await vi.waitFor(() => expect(host.textContent).toContain("Other day's body"));
    host.querySelector<HTMLElement>("a.page-ref")!.click();
    await vi.waitFor(() => expect(host.textContent).toContain("Declaring file body"));
    expect(paneRouter("main").route()).toMatchObject({ name, path: owner.id });
  } finally { dispose(); }
});

it.each(["yy-MM-dd", "MM-dd"].flatMap(format =>
  ["1926", "2026"].flatMap(year => ["-", "_"].map(separator => ({ format, year, separator }))),
))("opens the exact body in both panes for $year ($format, $separator)", async ({ format, year, separator }) => {
  setJournalFormats(format, null);
  const name = format === "MM-dd" ? "11-02" : "26-11-02";
  const journal = (year: string) => ({
    id: `journals/${year}_11_02.md`, kind: "journal" as const, name, title: name, pre_block: null,
    blocks: [{ id: year, raw: `Body written in ${year}`, collapsed: false, children: [] }],
  });
  const selected = journal(year);
  const otherYear = year === "1926" ? "2026" : "1926";
  const other = journal(otherYear);
  const written = [year, "11", "02"].join(separator);
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({
    rev: "1",
    entries: [{
      key: name, name, is_journal: true, day: Number(`${otherYear}1102`),
      target: { kind: "existing", id: other.id, others: [selected.id] },
      link: format === "MM-dd" ? { name, kind: "page" } : { name, kind: "journal", path: journal("2026").id },
      day_paths: [[selected.id, Number(`${year}1102`)]],
    }],
  });
  await refreshPageIndex();
  vi.spyOn(backend(), "getPage").mockImplementation(async requested => requested === written ? selected : other);
  const exact = vi.spyOn(backend(), "getPageByPath").mockImplementation(async path => path === selected.id ? selected : other);
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name, pageKind: "journal", path: other.id }], pos: 0, pinned: false }], activeIndex: 0 });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <><PageRef name={written} /><PageView /><RightSidebar /></>, host);
  try {
    const link = host.querySelector<HTMLElement>("a.page-ref")!;
    const body = `Body written in ${year}`;
    await vi.waitFor(() => expect(host.querySelector(".page-blocks")?.textContent).toContain(`Body written in ${otherYear}`));
    link.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: true }));
    await vi.waitFor(() => expect(host.querySelector(".rs-item-body")?.textContent).toContain(body));
    expect(exact.mock.calls.filter(([path]) => path === selected.id)).toHaveLength(1);
    link.click();
    await vi.waitFor(() => expect(host.querySelector(".page-blocks")?.textContent).toContain(body));
    expect(paneRouter("main").route()).toMatchObject({ name, path: selected.id });
  } finally { dispose(); }
});

it.each(["notes", "11-02"])("Shift-click opens a blank ordinary %s beside a warm same-name journal", async (name) => {
  setJournalFormats("MM-dd", null);
  const journal = {
    id: "journals/notes.md", name, kind: "journal" as const, title: name, pre_block: "icon:: Journal-only",
    blocks: [{ id: "journal-content", raw: "Journal-only body", collapsed: false, children: [] }],
  };
  loadSingle(journal);
  vi.spyOn(backend(), "pageInventory").mockResolvedValue({ rev: "1", entries: [
    { key: name, name, is_journal: true, day: null, target: { kind: "existing", id: journal.id, others: [] }, link: { name, kind: "page" } },
  ] });
  const read = vi.spyOn(backend(), "getPage").mockResolvedValue(null);
  await refreshPageIndex();
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <><PageRef name={name} /><RightSidebar /></>, host);
  try {
    host.querySelector("a.page-ref")!.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: true }));
    await vi.waitFor(() => expect(read).toHaveBeenCalledWith(name, "page"));
    await vi.waitFor(() => expect(host.querySelector(".rs-item-body .ls-block")).not.toBeNull());
    expect(host.querySelector(".rs-item")?.textContent).not.toContain("Journal-only");
    expect(host.querySelector("a.page-ref")?.textContent).not.toContain("Journal-only");
  } finally { dispose(); }
});
