import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../backend";
import { flushPage, loadedPage, resetStore } from "../document";
import type { PageMail } from "../document/host/protocol";
import { bindHost } from "../document/host/wiring";
import { applyConfigDerivedState } from "../graph";
import { setGraphMeta } from "../graphSession";
import { setJournalFormats } from "../journal";
import { mockBackend } from "../mock";
import { paneRouter, resetPaneLayoutToSingle, sameRoute } from "../navigation";
import { PaneContext } from "../paneContext";
import type { Route } from "../routeTypes";
import { applyParsedSession, buildPersistedSession, parsePersistedSession } from "../session";
import { maybeEditorIn } from "../tests/editorDriver";
import { setToasts } from "../toasts";
import { applySidebarSession, rightSidebar } from "../ui";
import { SurfaceContext } from "./Block";
import { PageView } from "./Page";
import { RightSidebar } from "./RightSidebar";

afterEach(() => {
  applySidebarSession({ right: false, items: [] });
  resetPaneLayoutToSingle();
  resetStore();
  setGraphMeta(null);
  setJournalFormats(null, null);
  setToasts([]);
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

const fixtures = [
  { config: ':journal/page-title-format "MM-dd"', name: "11-02", ext: "md", alias: false },
  { config: ':date-formatter "dd MMM" :preferred-format :org', name: "02 Nov", ext: "org", alias: false },
  { config: ':journal/page-title-format "EEEE"', name: "Monday", ext: "md", alias: false },
  { config: ':journal/page-title-format "MM-dd"', name: "11-02", ext: "md", alias: true },
  { config: ':journal/page-title-format "yy-MM-dd"', name: "26-11-02", ext: "md", alias: false },
  { config: ':date-formatter "dd.MM.yy" :preferred-format :org', name: "02.11.26", ext: "org", alias: false },
  { config: ':journal/page-title-format "MMM do, yyyy"', name: "26-11-02", ext: "md", alias: false },
];
let hostMail: ((mail: PageMail) => void) | undefined;

const savedPane = (paneId: string, ...history: Route[]) => ({
  kind: "pane", paneId, activeIndex: 0,
  tabs: [{ history, pos: history.length - 1, pinned: false }],
});

function restore(raw: unknown) {
  const parsed = parsePersistedSession(JSON.stringify(raw));
  if (!parsed) throw new Error("Expected a valid session");
  applyParsedSession(parsed);
}

for (const surface of ["tab", "split", "sidebar"] as const) {
  it.each(fixtures)(`${surface} retires a restored journal with an obsolete title for $config (alias $alias)`, async ({ config, name, ext, alias }) => {
    const datedPath = `journals/2026_11_02.${ext}`;
    const graph = mockBackend({ files: {
      "logseq/config.edn": `{${config}}`,
      [datedPath]: ext === "org" ? "* Original dated entry\r\n" : "- Original dated entry\r\n",
      "pages/Elsewhere.md": "- Previous page\n",
      ...(alias ? { "pages/Archive.md": `alias:: ${name}\n- Ordinary alias owner\n` } : {}),
    } });
    const loaded = await graph.loadGraph("");
    if (loaded.kind !== "loaded") throw new Error("Expected a loaded graph");
    applyConfigDerivedState(loaded.meta, null);
    const original = await graph.getPageByPath(datedPath);
    expect(original?.blocks[0].raw).toBe("Original dated entry");
    if (alias) expect((await graph.getPage(name, "page"))?.id).toBe("pages/Archive.md");

    const read = vi.spyOn(backend(), "getPage").mockImplementation(graph.getPage);
    vi.spyOn(backend(), "getPageByPath").mockImplementation(graph.getPageByPath);
    vi.spyOn(backend(), "onPageMail").mockImplementation((callback) => {
      hostMail = callback;
      return Promise.resolve(() => {});
    });
    vi.spyOn(backend(), "pageWindowReloaded").mockImplementation(graph.pageWindowReloaded);
    vi.spyOn(backend(), "pageOpen").mockImplementation(graph.pageOpen);
    vi.spyOn(backend(), "pageClose").mockImplementation(graph.pageClose);
    vi.spyOn(backend(), "pageSaveNow").mockImplementation(graph.pageSaveNow);
    vi.spyOn(backend(), "pageWait").mockImplementation(graph.pageWait);
    const submit = vi.spyOn(backend(), "pageSubmit").mockImplementation(graph.pageSubmit);
    await bindHost();
    if (!hostMail) throw new Error("Expected a bound page host");
    const unsubscribe = await graph.onPageMail(hostMail);
    const journal = { kind: "page", name, pageKind: "journal" } as const;
    const previous = { kind: "page", name: "Elsewhere", pageKind: "page" } as const;
    const paneId = surface === "split" ? "split-journal" : "main";
    const main = savedPane("main", previous);
    restore(surface === "sidebar" ? {
      layout: main, rightSidebar: true, rightSidebarItems: [journal],
    } : {
      layout: surface === "split"
        ? { kind: "split", dir: "row", children: [main, savedPane(paneId, previous, journal)] }
        : savedPane(paneId, previous, journal),
      focusedPaneId: paneId,
    });

    const router = paneRouter(paneId);
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => surface === "sidebar" ? <RightSidebar />
      : <PaneContext.Provider value={{ paneId, router }}>
          <SurfaceContext.Provider value={paneId === "main" ? "main" : `pane:${paneId}`}>
            <PageView />
          </SurfaceContext.Provider>
        </PaneContext.Provider>, root);
    const target = () => root.querySelector<HTMLButtonElement>(".page-trailing-block-target");
    const retired = () => surface === "sidebar" ? rightSidebar().length === 0 : sameRoute(router.route(), previous);
    try {
      await vi.waitFor(() => expect(retired() || target() || root.textContent?.includes("Original dated entry")).toBeTruthy());
      if (!retired()) {
        expect(root.textContent).not.toContain("Original dated entry");
        target()?.click();
        await vi.waitFor(() => expect(maybeEditorIn(root)).not.toBeNull());
        const editor = maybeEditorIn(root)!;
        editor.input("Text intended for the dated journal");
        editor.element.blur();
        await flushPage(name);
      }
    } finally { dispose(); unsubscribe(); }

    const reopened = buildPersistedSession();
    resetStore();
    restore(reopened);
    expect(await graph.getPageByPath(`journals/${name}.${ext}`)).toBeNull();
    if (name === "26-11-02") {
      expect(await graph.getPageByPath(`journals/0026_11_02.${ext}`)).toBeNull();
    }
    expect(await graph.getPageByPath(datedPath)).toEqual(original);
    expect(submit).not.toHaveBeenCalled();
    expect(read.mock.calls.filter(([target]) => target === name)).toEqual([[name, "journal"]]);
    if (surface === "sidebar") expect(rightSidebar()).toEqual([]);
    else {
      expect(paneRouter(paneId).route()).toMatchObject(previous);
      expect(paneRouter(paneId).canGoForward()).toBe(false);
    }
  });
}

it("restores a pathless journal using the title pattern when the file pattern rejects the year", async () => {
  const name = "02-11-26";
  const graph = mockBackend({ files: {
    "logseq/config.edn": '{:journal/file-name-format "yyyy-MM-dd" :journal/page-title-format "dd-MM-y"}',
    "journals/0002-11-26.md": "- November 26 of year 2\n",
    "journals/0026-11-02.md": "- November 2 of year 26\n",
  } });
  const loaded = await graph.loadGraph("");
  if (loaded.kind !== "loaded") throw new Error("Expected a loaded graph");
  applyConfigDerivedState(loaded.meta, null);
  vi.spyOn(backend(), "getPage").mockImplementation(graph.getPage);
  restore({ layout: savedPane("main", { kind: "page", name, pageKind: "journal" }) });
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <PageView />, root);
  try {
    await vi.waitFor(() => expect(root.textContent).toContain("November 2 of year 26"));
    expect(root.textContent).not.toContain("November 26 of year 2");
  } finally { dispose(); }
});

const pathlessTitles = [
  { file: "yy-MM-dd", title: "yy-MM-dd", name: "26-11-02", path: "journals/26-11-02.md", year: "2026" },
  { file: "yy_MM_dd", title: "yy_MM_dd", name: "26_11_02", path: "journals/26_11_02.md", year: "2026" },
  { file: "dd.MM.yy", title: "dd.MM.yy", name: "02.11.26", path: "journals/02.11.26.org", year: "2026" },
  { file: "y-MM-dd", title: "yy-MM-dd", name: "26-11-02", path: "journals/26-11-02.md", year: "0026" },
];

for (const surface of ["tab", "split", "sidebar", "collapsed sidebar"] as const) {
  it.each(pathlessTitles)(`restores a pathless ${surface} under the read title (file $file, title $title)`, async ({ file, title, name, path, year }) => {
    const org = path.endsWith(".org");
    const body = "Original dated entry from the restored file";
    const graph = mockBackend({ files: {
      "logseq/config.edn": `{:journal/file-name-format "${file}" :journal/page-title-format "${title}"${org ? " :preferred-format :org" : ""}}`,
      [path]: `${org ? "*" : "-"} ${body}\r\n`,
    } });
    const loaded = await graph.loadGraph("");
    if (loaded.kind !== "loaded") throw new Error("Expected a loaded graph");
    applyConfigDerivedState(loaded.meta, null);
    const currentName = `Nov 2nd, ${year}`;
    expect(await graph.getPage(name, "journal")).toMatchObject({ id: path, name: currentName, kind: "journal" });
    const read = vi.spyOn(backend(), "getPage").mockImplementation(graph.getPage);
    const exact = vi.spyOn(backend(), "getPageByPath").mockImplementation(graph.getPageByPath);
    const saved = { kind: "page", name, pageKind: "journal" } as const;
    const main = savedPane("main", { kind: "journals" });
    const paneId = surface === "split" ? "split-journal" : "main";
    const collapsed = surface === "collapsed sidebar";
    const sidebar = collapsed || surface === "sidebar";
    restore(sidebar ? {
      layout: main, rightSidebar: true, rightSidebarItems: [{ ...saved, collapsed }],
    } : {
      layout: surface === "split"
        ? { kind: "split", dir: "row", children: [main, savedPane(paneId, saved)] }
        : savedPane(paneId, saved),
      focusedPaneId: paneId,
    });

    const router = paneRouter(paneId);
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => sidebar ? <RightSidebar />
      : <PaneContext.Provider value={{ paneId, router }}>
          <SurfaceContext.Provider value={paneId === "main" ? "main" : `pane:${paneId}`}>
            <PageView />
          </SurfaceContext.Provider>
        </PaneContext.Provider>, root);
    try {
      if (collapsed) {
        expect(read).not.toHaveBeenCalled();
        expect(exact).not.toHaveBeenCalled();
        root.querySelector<HTMLButtonElement>("[data-right-sidebar-item-toggle]")!.click();
      }
      await vi.waitFor(() => {
        expect(root.textContent).toContain(body);
        const target = sidebar ? rightSidebar()[0] : router.route();
        expect(target).toMatchObject({ name: currentName, pageKind: "journal" });
        expect(loadedPage(currentName)?.id).toBe(path);
        if (sidebar) expect(root.querySelector(".rs-item-title")?.textContent).toBe(currentName);
      });
      expect(read.mock.calls).toEqual(sidebar ? [[name, "journal"]] : [[name, "journal"], [currentName, "journal"]]);
      expect(exact).not.toHaveBeenCalled();
    } finally { dispose(); }
  });
}

it.each([
  { config: ':journal/page-title-format "yy-MM-dd"', name: "26-11-02", ext: "md", collapsed: false },
  { config: ':journal/page-title-format "yy-MM-dd"', name: "26-11-02", ext: "md", collapsed: true },
  { config: ':date-formatter "dd.MM.yy" :preferred-format :org', name: "02.11.26", ext: "org", collapsed: false },
  { config: ':date-formatter "dd.MM.yy" :preferred-format :org', name: "02.11.26", ext: "org", collapsed: true },
])("restores an exact sidebar journal saved as $name (collapsed $collapsed)", async ({ config, name, ext, collapsed }) => {
  const path = `journals/2026_11_02.${ext}`;
  const graph = mockBackend({ files: {
    "logseq/config.edn": `{${config}}`,
    [path]: ext === "org" ? "* Original dated entry\r\n" : "- Original dated entry\r\n",
  } });
  const loaded = await graph.loadGraph("");
  if (loaded.kind !== "loaded") throw new Error("Expected a loaded graph");
  applyConfigDerivedState(loaded.meta, null);
  const original = await graph.getPageByPath(path);
  expect(original?.blocks[0].raw).toBe("Original dated entry");
  const read = vi.spyOn(backend(), "getPageByPath").mockImplementation(graph.getPageByPath);
  const named = vi.spyOn(backend(), "getPage").mockImplementation(graph.getPage);
  const item = { kind: "page", name, pageKind: "journal", path, collapsed } as const;
  restore({ layout: savedPane("main", { kind: "journals" }), rightSidebar: true, rightSidebarItems: [item] });

  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <RightSidebar />, root);
  try {
    if (collapsed) {
      expect(read).not.toHaveBeenCalled();
      expect(root.textContent).not.toContain("Original dated entry");
      root.querySelector<HTMLButtonElement>("[data-right-sidebar-item-toggle]")!.click();
    }
    await vi.waitFor(() => expect(root.textContent).toContain("Original dated entry"));
    expect(root.querySelector(".rs-item-title")?.textContent).toBe("Nov 2nd, 2026");
    expect(rightSidebar()[0]).toMatchObject({ name: "Nov 2nd, 2026", path, pageKind: "journal" });
    expect(read.mock.calls.map(([requested]) => requested)).toEqual([path]);
    expect(named).not.toHaveBeenCalled();
    expect(await graph.getPageByPath(path)).toEqual(original);
  } finally { dispose(); }
});

it.each(["tab", "split", "sidebar"] as const)("restores a %s pinned to a short-year file under its read identity", async (surface) => {
  const path = "pages/26-11-02.md";
  const body = "Original notes from the short-year file";
  const graph = mockBackend({ files: { [path]: `- ${body}\r\n` } });
  const loaded = await graph.loadGraph("");
  if (loaded.kind !== "loaded") throw new Error("Expected a loaded graph");
  applyConfigDerivedState(loaded.meta, null);
  vi.spyOn(backend(), "getPageByPath").mockImplementation(graph.getPageByPath);
  const saved = { kind: "page", name: "Nov 2nd, 0026", pageKind: "journal", path } as const;
  const expected = { name: "26-11-02", pageKind: "page", path };
  const main = savedPane("main", { kind: "journals" });
  const paneId = surface === "split" ? "split-journal" : "main";
  restore(surface === "sidebar" ? {
    layout: main, rightSidebar: true, rightSidebarItems: [saved],
  } : {
    layout: surface === "split"
      ? { kind: "split", dir: "row", children: [main, savedPane(paneId, saved)] }
      : savedPane(paneId, saved),
    focusedPaneId: paneId,
  });
  const router = paneRouter(paneId);
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => surface === "sidebar" ? <RightSidebar />
    : <PaneContext.Provider value={{ paneId, router }}>
        <SurfaceContext.Provider value={paneId === "main" ? "main" : `pane:${paneId}`}>
          <PageView />
        </SurfaceContext.Provider>
      </PaneContext.Provider>, root);
  try {
    await vi.waitFor(() => expect(root.textContent).toContain(body));
    if (surface === "sidebar") {
      expect(root.querySelector(".rs-item-title")?.textContent).toBe(expected.name);
      expect(rightSidebar()[0]).toMatchObject(expected);
    } else {
      expect(router.route()).toMatchObject(expected);
    }
  } finally { dispose(); }
});

it.each([
  { name: "11-02", pageKind: "journal", literal: true },
  { name: "2026-11-03", pageKind: "journal", literal: false },
  { name: "11-02", pageKind: "page", literal: false },
] as const)("keeps $pageKind $name editable on restore (literal file $literal)", async ({ name, pageKind, literal }) => {
  const graph = mockBackend({ files: {
    "logseq/config.edn": '{:journal/page-title-format "MM-dd"}',
    ...(literal ? { "journals/11-02.md": "- Literal journal file\n" } : {}),
  } });
  const loaded = await graph.loadGraph("");
  if (loaded.kind !== "loaded") throw new Error("Expected a loaded graph");
  applyConfigDerivedState(loaded.meta, null);
  if (!literal) expect(await graph.getPage(name, pageKind)).toBeNull();
  vi.spyOn(backend(), "getPage").mockImplementation(graph.getPage);
  const target = { kind: "page", name, pageKind } as const;
  restore({ layout: savedPane("main", target) });
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <PageView />, root);
  try {
    await vi.waitFor(() => expect(root.querySelector(".page-trailing-block-target")).not.toBeNull());
    expect(paneRouter("main").route()).toEqual(target);
    if (literal) expect(root.textContent).toContain("Literal journal file");
  } finally { dispose(); }
});
