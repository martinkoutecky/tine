import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { loadedPage, resetStore } from "../document";
import { endEdit, startEditing } from "../document/editorController";
import { applyConfigDerivedState } from "../graph";
import { setGraphMeta } from "../graphSession";
import { GRAPH_CONFIG_DEFAULTS } from "../graphConfigDefaults.gen";
import { setJournalFormats } from "../journal";
import { mockBackend } from "../backends/mock";
import { pageIdentityKey } from "../pageIdentity";
import { mainPaneRouter, resetTabsToJournals } from "../navigation/router";
import { refreshPageIndex, resetPageIndex } from "../pageIndex";
import { applySidebarSession } from "../ui";
import { setToasts } from "../toasts";
import type { PageRead, Served } from "../types";
import type { PageInventoryWire, PageInventoryEntryWire } from "../interface/ipc.gen";
import { PageView } from "../render/Page";
import { RightSidebar } from "../shell/RightSidebar";

const page = (name: string, id: string, raw: string, kind: PageRead["kind"] = "page"): PageRead => ({
  name, title: name, id, kind, rev: id, pre_block: null,
  blocks: [{ id: `${id}-body`, raw, collapsed: false, children: [] }],
});

const disposers: (() => void)[] = [];
afterEach(() => {
  for (const dispose of disposers.splice(0).reverse()) dispose();
  endEdit("graph-switch");
  applySidebarSession({ rightSidebar: false, rightSidebarItems: [] });
  resetStore();
  resetTabsToJournals();
  resetPageIndex();
  setGraphMeta(null);
  setJournalFormats(GRAPH_CONFIG_DEFAULTS.journal_page_title_format, GRAPH_CONFIG_DEFAULTS.journal_file_name_format);
  setToasts([]);
  vi.restoreAllMocks();
  document.body.replaceChildren();
});

async function fixture(name: string, kind: PageRead["kind"], canonicalPath: string, twinPath: string, publish = true) {
  const canonical = page(name, canonicalPath, "Canonical body", kind);
  const twin = page(name, twinPath, `Twin body [[${name}]]`);
  const links = page("Links", "pages/Links.md", `Referrer [[${name}]]`);
  const row: PageInventoryEntryWire = {
    key: pageIdentityKey(name), name, is_journal: kind === "journal", day: null,
    target: { kind: "existing", id: canonicalPath, others: [twinPath] },
    link: { name, kind },
  };
  let releaseInventory!: (inventory: Served<PageInventoryWire>) => void;
  const inventory = new Promise<Served<PageInventoryWire>>(resolve => { releaseInventory = resolve; });
  const publishInventory = async () => {
    releaseInventory({ rev: "1", answer: { unreadable: [], entries: [row] } });
    await refreshPageIndex();
  };
  vi.spyOn(backend(), "pageInventory").mockReturnValue(inventory);
  resetPageIndex();
  if (publish) await publishInventory();
  const namedRead = vi.spyOn(backend(), "getPage").mockImplementation(async wanted => wanted === name ? canonical : links);
  const pathRead = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(twin);
  return { canonical, twin, links, namedRead, pathRead, publishInventory };
}

function mount(view: () => import("solid-js").JSX.Element) {
  const host = document.createElement("div");
  document.body.append(host);
  disposers.push(render(view, host));
  return host;
}

function route(page: PageRead, path?: string) {
  mainPaneRouter.replaceActiveRoute({ kind: "page", name: page.name, pageKind: page.kind, path });
}

async function clickLink(host: HTMLElement, shiftKey = false) {
  const link = await vi.waitFor(() => {
    const link = host.querySelector("a.page-ref");
    expect(link).toBeTruthy();
    return link!;
  });
  link.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey }));
}

it.each([
  ["yy-MM-dd", "2026-11-02", "November 2026 entry"],
  ["dd.MM.yy", "2026-11-02", "November 2026 entry"],
  ["yy-MM-dd", "26-11-02", null],
  ["dd.MM.yy", "02.11.26", null],
  ["yyyy-MM-dd", "26-11-02", null],
  ["yyyy-MM-dd", "26_11_02", null],
  ["MMM do, yyyy", "Nov 2nd, 26", null],
] as const)("follows a date-shaped link under %s: [[%s]]", async (pattern, name, content) => {
  const graph = mockBackend({ files: {
    "logseq/config.edn": `{:journal/page-title-format "${pattern}"}`,
    "journals/1926_11_02.md": "- November 1926 entry\n",
    "journals/2026_11_02.md": "- November 2026 entry\n",
    "pages/Links.md": `- [[${name}]]\n`,
  } });
  const loaded = await graph.loadGraph("");
  if (loaded.kind !== "loaded") throw new Error("Expected a loaded graph");
  applyConfigDerivedState(loaded.meta, null);
  const read = vi.spyOn(backend(), "getPage").mockImplementation(graph.getPage);
  vi.spyOn(backend(), "writtenProposal").mockImplementation(graph.writtenProposal);
  vi.spyOn(backend(), "pageInventory").mockImplementation(graph.pageInventory);
  await refreshPageIndex();
  mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Links", pageKind: "page" });
  const host = mount(() => <PageView />);
  await clickLink(host);
  if (content) {
    const journalRead = await vi.waitFor(() => {
      const readIndex = read.mock.calls.findIndex(([text, kind]) => text === name && kind === undefined);
      expect(readIndex).toBeGreaterThanOrEqual(0);
      return read.mock.results[readIndex].value;
    });
    expect(journalRead).toMatchObject({ id: "journals/2026_11_02.md", name: "Nov 2nd, 2026" });
    await vi.waitFor(() => expect(host.textContent).toContain(content));
    expect(mainPaneRouter.route()).toMatchObject({ name: "Nov 2nd, 2026", pageKind: "journal", path: "journals/2026_11_02.md" });
    expect(host.textContent).not.toContain("November 1926 entry");
  } else {
    await vi.waitFor(() => expect(mainPaneRouter.route()).toMatchObject({ name, pageKind: "page" }));
    expect(backend().writtenProposal).toHaveBeenCalledWith(name);
    await vi.waitFor(() => expect(host.querySelector(".page-trailing-block-target")).not.toBeNull());
  }
});

it.each([
  ["Foo", "page", "pages/Foo.md", "pages/x.md"],
  ["notes", "journal", "journals/notes.md", "pages/notes.md"],
] as const)("opens %s by name after the same pane showed its twin by path", async (name, kind, canonicalPath, twinPath) => {
  const { twin, links, namedRead, pathRead } = await fixture(name, kind, canonicalPath, twinPath);
  route(twin, twinPath);
  const main = mount(() => <PageView />);
  await vi.waitFor(() => expect(main.querySelector(".page-blocks")?.textContent).toContain("Twin body"));
  route(links);
  await clickLink(main);
  await vi.waitFor(() => expect(main.querySelector(".page-blocks")?.textContent).toContain("Canonical body"));
  expect(namedRead.mock.calls.filter(([wanted]) => wanted === name)).toEqual([[name]]);
  expect(mainPaneRouter.route()).toMatchObject({ name, pageKind: kind, path: canonicalPath });
  expect(pathRead).toHaveBeenCalledTimes(1);
});

it("Shift-click opens the canonical body in the sidebar and retires the replaced twin body", async () => {
  const { canonical, twin, namedRead, pathRead } = await fixture("Foo", "page", "pages/Foo.md", "pages/x.md");
  let deliver!: (page: PageRead) => void;
  namedRead.mockImplementationOnce(() => new Promise(resolve => { deliver = resolve; }));
  route(twin, twin.id);
  const main = mount(() => <PageView />);
  const sidebar = mount(() => <RightSidebar />);
  await clickLink(main, true);
  expect(sidebar.textContent).not.toContain("Twin body");
  await vi.waitFor(() => expect(namedRead).toHaveBeenCalledOnce());
  deliver(canonical);
  await vi.waitFor(() => expect(sidebar.textContent).toContain("Canonical body"));
  expect(sidebar.textContent).not.toContain("Twin body");
  expect(main.querySelector(".page-blocks")).toBeNull();
  expect(namedRead).toHaveBeenCalledOnce();
  expect(pathRead).toHaveBeenCalledOnce();
});

it("retains a twin with an active edit and reads by name when it becomes replaceable", async () => {
  const { twin, namedRead } = await fixture("Foo", "page", "pages/Foo.md", "pages/x.md");
  route(twin, twin.id);
  const main = mount(() => <PageView />);
  const sidebar = mount(() => <RightSidebar />);
  await vi.waitFor(() => expect(main.querySelector(".page-blocks")?.textContent).toContain("Twin body"));
  startEditing(loadedPage("Foo")!.roots[0], 0);
  applySidebarSession({ rightSidebar: true, rightSidebarItems: [{ kind: "page", name: "Foo", pageKind: "page" }] });
  await vi.waitFor(() => expect(sidebar.textContent).toContain("pages/x.md"));
  expect(loadedPage("Foo")?.id).toBe("pages/x.md");
  expect(sidebar.textContent).not.toContain("Twin body");
  endEdit("blur");
  await vi.waitFor(() => expect(sidebar.textContent).toContain("Canonical body"));
  expect(namedRead).toHaveBeenCalledTimes(2);
});

it.each(["an exact open", "a cold named read"] as const)("reads the canonical body when inventory arrives after a restored sidebar item shows %s", async initial => {
  const { twin, namedRead, pathRead, publishInventory } = await fixture("Foo", "page", "pages/Foo.md", "pages/x.md", false);
  let main: HTMLElement | undefined;
  if (initial === "an exact open") {
    route(twin, twin.id);
    main = mount(() => <PageView />);
    await vi.waitFor(() => expect(main?.querySelector(".page-blocks")?.textContent).toContain("Twin body"));
  } else {
    namedRead.mockResolvedValueOnce(twin);
  }
  applySidebarSession({ rightSidebar: true, rightSidebarItems: [{ kind: "page", name: "Foo", pageKind: "page" }] });
  const sidebar = mount(() => <RightSidebar />);
  await vi.waitFor(() => expect(sidebar.querySelector(".rs-item-body")?.textContent).toContain("Twin body"));
  const readsBeforePublication = initial === "an exact open" ? 0 : 1;
  expect(namedRead).toHaveBeenCalledTimes(readsBeforePublication);

  await publishInventory();
  await vi.waitFor(() => expect(sidebar.querySelector(".rs-item-body")?.textContent).toContain("Canonical body"));
  expect(namedRead).toHaveBeenCalledTimes(readsBeforePublication + 1);
  expect(namedRead).toHaveBeenLastCalledWith("Foo", "page");
  expect(pathRead).toHaveBeenCalledTimes(1 - readsBeforePublication);
  if (main) expect(main.querySelector(".page-blocks")).toBeNull();
});

it("reads the canonical file when the name has no loaded slot", async () => {
  const { canonical, namedRead, pathRead } = await fixture("Foo", "page", "pages/Foo.md", "pages/x.md");
  route(canonical);
  const main = mount(() => <PageView />);
  await vi.waitFor(() => expect(main.querySelector(".page-blocks")?.textContent).toContain("Canonical body"));
  expect(namedRead).toHaveBeenCalledOnce();
  expect(pathRead).not.toHaveBeenCalled();
});

it("does not repeatedly read distinct sidebar targets sharing one name slot", async () => {
  const { twin, namedRead, pathRead } = await fixture("notes", "journal", "journals/notes.md", "pages/notes.md");
  const ordinary = { kind: "page", name: "notes", pageKind: "page", path: twin.id } as const;
  const journal = { kind: "page", name: "notes", pageKind: "journal" } as const;
  // Hold a third read so a broken implementation cannot keep the test busy.
  pathRead.mockResolvedValueOnce(twin).mockResolvedValueOnce(twin).mockImplementation(() => new Promise(() => {}));
  applySidebarSession({ rightSidebar: true, rightSidebarItems: [ordinary] });
  const sidebar = mount(() => <RightSidebar />);
  await vi.waitFor(() => expect(sidebar.textContent).toContain("Twin body"));
  applySidebarSession({ rightSidebar: true, rightSidebarItems: [journal, ordinary] });
  await vi.waitFor(() => expect(sidebar.textContent).toContain("Canonical body"));
  await Promise.resolve();
  expect(pathRead).toHaveBeenCalledOnce();
  expect(namedRead).toHaveBeenCalledOnce();
});
