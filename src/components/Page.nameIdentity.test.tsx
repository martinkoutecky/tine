import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../backend";
import { pageByName, resetStore } from "../document";
import { endEdit, startEditing } from "../editorController";
import { setJournalFormats } from "../journal";
import { pageIdentityKey } from "../pageIdentity";
import { mainPaneRouter, resetTabsToJournals } from "../navigation/router";
import { refreshPageIndex, resetPageIndex } from "../pageIndex";
import { applySidebarSession } from "../ui";
import type { PageInventory, PageInventoryEntry, PageRead } from "../types";
import { PageView } from "./Page";
import { RightSidebar } from "./RightSidebar";
import { publishNames } from "../tests/namePublication.test.support";

const page = (name: string, id: string, raw: string, kind: PageRead["kind"] = "page"): PageRead => ({
  name, title: name, id, kind, rev: id, pre_block: null,
  blocks: [{ id: `${id}-body`, raw, collapsed: false, children: [] }],
});

const disposers: (() => void)[] = [];
afterEach(() => {
  for (const dispose of disposers.splice(0).reverse()) dispose();
  endEdit("graph-switch");
  applySidebarSession({ right: false, items: [] });
  resetStore();
  resetTabsToJournals();
  resetPageIndex();
  setJournalFormats(null, null);
  vi.restoreAllMocks();
  document.body.replaceChildren();
});

async function fixture(name: string, kind: PageRead["kind"], canonicalPath: string, twinPath: string, publish = true) {
  const canonical = page(name, canonicalPath, "Canonical body", kind);
  const twin = page(name, twinPath, `Twin body [[${name}]]`);
  const links = page("Links", "pages/Links.md", `Referrer [[${name}]]`);
  const row: PageInventoryEntry = {
    key: pageIdentityKey(name), name, is_journal: kind === "journal", day: null,
    target: { kind: "existing", id: canonicalPath, others: [twinPath] },
    link: { name, kind },
  };
  let releaseInventory!: (inventory: PageInventory) => void;
  const inventory = new Promise<PageInventory>(resolve => { releaseInventory = resolve; });
  const publishInventory = async () => {
    releaseInventory({ rev: "1", entries: [row] });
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

it("loads the written day's proposal when only another journal displays its spelling", async () => {
  const title = "2026_09_11";
  const format = "yyyy_dd_MM";
  const proposal = "journals/2026_09_11.md";
  const source = page("Links", "pages/Links.md", `Written [[${title}]]`);
  const publication = await publishNames({
    "logseq/config.edn": `{:journal/page-title-format "${format}" :journal/file-name-format "yyyy_MM_dd"}`,
    "journals/2026_11_09.md": "- November body\n",
    [source.id!]: `- Written [[${title}]]\n`,
  }, title);
  disposers.push(publication.close);
  setJournalFormats(format, "yyyy_MM_dd");
  vi.spyOn(backend(), "pageInventory").mockImplementation(async () => publication.inventory());
  vi.spyOn(backend(), "getPage").mockImplementation(async (name, kind) =>
    name === source.name ? source : publication.readName(name, kind));
  await refreshPageIndex();
  route(source);
  const view = mount(() => <PageView />);
  await clickLink(view);
  await vi.waitFor(() => {
    expect(pageByName(title)?.proposalPath).toBe(proposal);
    expect(view.querySelector(".page-trailing-block-target")).not.toBeNull();
    expect(view.textContent).not.toContain("November body");
  });
});

it("retires a pathless month label when its published journal body has disappeared", async () => {
  const title = "2026-11";
  const publication = await publishNames({
    "logseq/config.edn": '{:journal/page-title-format "yyyy-MM" :journal/file-name-format "yyyy_MM_dd"}',
    "journals/2026_11_09.md": "- November body\n",
  }, title);
  disposers.push(publication.close);
  setJournalFormats("yyyy-MM", "yyyy_MM_dd");
  const read = vi.spyOn(backend(), "getPage").mockResolvedValue(null);
  mainPaneRouter.replaceActiveRoute({ kind: "page", name: title, pageKind: "journal" });
  mount(() => <PageView />);
  await vi.waitFor(() => {
    expect(read).toHaveBeenCalledWith(title, "journal");
    expect(mainPaneRouter.route().kind).toBe("journals");
  });
  expect(pageByName(title)).toBeUndefined();
});

it.each([
  ["Foo", "page", "pages/Foo.md", "pages/x.md"],
  ["notes", "journal", "journals/notes.md", "pages/notes.md"],
] as const)("opens %s by name after the same pane showed its twin by path", async (name, kind, canonicalPath, twinPath) => {
  const { canonical, twin, links, namedRead, pathRead } = await fixture(name, kind, canonicalPath, twinPath);
  if (kind === "journal") {
    const publication = await publishNames({ [canonicalPath]: "- Canonical body\n", [twinPath]: "- Twin body\n" }, name);
    disposers.push(publication.close);
    pathRead.mockImplementation(async path => path === canonicalPath ? canonical : twin);
  }
  route(twin, twinPath);
  const main = mount(() => <PageView />);
  await vi.waitFor(() => expect(main.querySelector(".page-blocks")?.textContent).toContain("Twin body"));
  route(links);
  await clickLink(main);
  await vi.waitFor(() => expect(main.querySelector(".page-blocks")?.textContent).toContain("Canonical body"));
  expect(namedRead.mock.calls.filter(([wanted]) => wanted === name)).toEqual(kind === "journal" ? [] : [[name, kind]]);
  expect(pathRead.mock.calls.map(([path]) => path)).toEqual(kind === "journal" ? [twinPath, canonicalPath] : [twinPath]);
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
  startEditing(pageByName("Foo")!.roots[0], 0);
  applySidebarSession({ right: true, items: [{ kind: "page", name: "Foo", pageKind: "page" }] });
  await vi.waitFor(() => expect(sidebar.textContent).toContain("pages/x.md"));
  expect(pageByName("Foo")?.id).toBe("pages/x.md");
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
  applySidebarSession({ right: true, items: [{ kind: "page", name: "Foo", pageKind: "page" }] });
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
  const { canonical, twin, namedRead, pathRead } = await fixture("notes", "journal", "journals/notes.md", "pages/notes.md");
  const ordinary = { kind: "page", name: "notes", pageKind: "page", path: twin.id } as const;
  const journal = { kind: "page", name: "notes", pageKind: "journal", path: canonical.id } as const;
  // Hold a third read so a broken implementation cannot keep the test busy.
  pathRead.mockResolvedValueOnce(twin).mockResolvedValueOnce(canonical).mockImplementation(() => new Promise(() => {}));
  applySidebarSession({ right: true, items: [ordinary] });
  const sidebar = mount(() => <RightSidebar />);
  await vi.waitFor(() => expect(sidebar.textContent).toContain("Twin body"));
  applySidebarSession({ right: true, items: [journal, ordinary] });
  await vi.waitFor(() => expect(sidebar.textContent).toContain("Canonical body"));
  await Promise.resolve();
  expect(pathRead.mock.calls.map(([path]) => path)).toEqual([twin.id, canonical.id]);
  expect(namedRead).not.toHaveBeenCalled();
});
