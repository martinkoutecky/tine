import { blockNow, pageNow, readNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { JSX } from "solid-js";
import { Block } from "../render/BlockView";
import { initParser } from "../text/parse";
import { backend } from "../interface/backend";
import { answerRead, resetStore, setRaw } from "../document";
import { setDoc, type FeedPage, type Node as StoreNode } from "../document/model";
import { bumpGraphEpoch } from "../graphSession";
import { resetSharedQueryResultsForTests } from "./queryResultCache";
import { resetTabsToJournals, type PaneRouter } from "../navigation/router";
import { QueryWorkspace, type QueryWorkspaceDependencies } from "./QueryWorkspace";
import type { QueryRoute } from "../navigation/routeTypes";
import type { QueryResult, Query, ExplainEmptyResult } from "./index";
import * as blockHitsMod from "./blockHits";
import { PAGES_AND_BLOCKS } from "./queryMacroSupport";
import { clearTransientLayersForTest } from "../actions/transientLayers";
import { resetQueryTextOpenForTests, resetSearchResultsOpenInThisTabForTests } from "../prefs/navSettings";

const saveFixture = vi.hoisted(() => ({
  actual: null as Record<string, unknown> | null,
  markDirty: vi.fn(),
  persistTransfer: vi.fn(async () => true),
}));
vi.mock("../document/host/wiring", () => new Proxy({}, {
  get: (_target, key) => key === "then" ? undefined : key === "markDirty" ? saveFixture.markDirty
    : key === "persistTransfer" ? saveFixture.persistTransfer : saveFixture.actual?.[key as string],
  has: () => true,
}));

beforeAll(async () => {
  saveFixture.actual = await vi.importActual("../document/host/wiring");
  await initParser();
});

afterEach(() => {
  vi.restoreAllMocks();
  clearTransientLayersForTest();
  resetQueryTextOpenForTests(false);
  resetSearchResultsOpenInThisTabForTests(false);
  resetSharedQueryResultsForTests();
  resetTabsToJournals();
  resetStore();
  document.body.innerHTML = "";
});

function loadMacroBlock(raw: string) {
  const node: StoreNode = { id: "qhost", raw, parent: null, children: [], collapsed: false, page: "Main", ...blockNow() };
  const page: FeedPage = { name: "Main", title: "Main", kind: "page", roots: ["qhost"], preBlock: null, format: "md", readOnly: false, guide: false, ...pageNow() };
  setDoc({ byId: { qhost: node }, pages: [page], feed: ["Main"], loaded: true });
}

function mount(view: () => JSX.Element) {
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(view, root);
  return { root, dispose: () => { dispose(); root.remove(); } };
}

function routerMock(route: QueryRoute): PaneRouter {
  return {
    route: vi.fn(() => route),
    updateActiveQuery: vi.fn(),
    replaceActiveRoute: vi.fn(),
    openPage: vi.fn(),
    openInNewTab: vi.fn(),
    openPageTarget: vi.fn(),
    openPageAtBlock: vi.fn(),
  } as unknown as PaneRouter;
}

function makeWorkspaceDeps(overrides: Partial<QueryWorkspaceDependencies> = {}): QueryWorkspaceDependencies {
  const parsed: Query = { anchor: "block", filter: { kind: "true" }, diagnostics: [], source: { kind: "tql", original: "@block" } };
  return {
    serializeDsl: vi.fn(async (s: string) => ({ query: `{{query ${s}}}`, properties: [] })),
    resolvePage: vi.fn(async (name: string) => ({ kind: "absent" as const, id: `pages/${name}.md` })),
    createPage: vi.fn(async () => "rev-1"),
    runGraphSearch: vi.fn(async () => ({ rev: "0", answer: { hits: [], diagnostics: [], explanation: { branches: [] }, cancelled: false } })),
    closeSearchWorkspace: vi.fn(async () => {}),
    parseQuery: vi.fn(async () => ({ query: parsed, view: {} })),
    queryRun: vi.fn(async () => ({
      rev: "0",
      answer: { anchor: "block" as const, groups: [], diagnostics: [], report: { ran: [], ignored: [], supported: true }, total: 0, exceeded: false },
    })),
    queryExplainEmpty: vi.fn(async () => ({ rows: [], diagnostics: [], report: { ran: [], ignored: [], supported: true } })),
    ...overrides,
  };
}

describe("DSL blockHits reactive selector & workspace ownership", () => {
  it("QueryMacro bypasses dslBlockHits in non-friendly List and projects reactively when switching to Search", async () => {
    const spy = vi.spyOn(blockHitsMod, "dslBlockHits");
    const answer: QueryResult = {
      anchor: "block",
      groups: [{
        page: "Tasks",
        kind: "page",
        format: "md",
        blocks: [
          { id: "t1", raw: "TODO [#A] **Alpha** task", properties: [], children: [], collapsed: false, breadcrumb: [] },
          { id: "t2", raw: "Beta item", properties: [], children: [], collapsed: false, breadcrumb: [] },
        ], ...readNow(),
      }],
      diagnostics: [],
      report: { ran: [], ignored: [], supported: true },
      total: 2,
      exceeded: false,
    };
    bumpGraphEpoch();
    loadMacroBlock("{{tine-query @block and task = 'TODO'}}\ntine.view:: list");
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer });

    const { root, dispose } = mount(() => <Block id="qhost" />);
    try {
      await vi.waitFor(() => expect(root.querySelector(".query-count")?.textContent).toBe("2"));
      expect(root.querySelector(".query-search-results")).toBeNull();
      expect(spy).not.toHaveBeenCalled();

      // Switch view reactively to Search: dslBlockHits projects with face="macro".
      setRaw("qhost", "{{tine-query @block and task = 'TODO'}}\ntine.view:: search");
      await vi.waitFor(() => expect(root.querySelectorAll(".query-search-results button").length).toBeGreaterThanOrEqual(2));
      expect(spy).toHaveBeenCalledWith(answer.groups, "macro");
      expect(root.querySelector(".query-count")?.textContent).toBe("2");
      expect(root.textContent).toContain("Alpha");
    } finally {
      dispose();
    }
  });

  it("QueryWorkspace handles page-only bypass, both-families order/truncations, diagnostics and lazy explanations", async () => {
    const spy = vi.spyOn(blockHitsMod, "dslBlockHits");
    const pageRoute: QueryRoute = { kind: "query", id: "ws-page-only", sourceKind: "dsl", source: "{{tine-query @page}}", presentation: "search" };
    const pageAnswer: QueryResult = {
      anchor: "page",
      pages: [{ name: "Guide", kind: "page", path: "pages/Guide.md", properties: [] }],
      diagnostics: [
        { kind: "not_applicable", message: "must stay hidden", disabled: true },
        { kind: "syntax", message: "visible warning", disabled: false },
      ],
      report: { ran: [], ignored: ["raw-clause"], supported: true },
      total: 1,
      exceeded: false,
      as_of_day: 20261216,
    };
    const pageDeps = makeWorkspaceDeps({
      parseQuery: vi.fn(async () => ({ query: { anchor: "page" as const, filter: { kind: "true" as const }, diagnostics: [], source: { kind: "tql" as const, original: "@page" } }, view: {} })),
      queryRun: vi.fn(async () => ({ rev: "7", answer: pageAnswer })),
    });
    bumpGraphEpoch();
    const { root: pRoot, dispose: pDispose } = mount(() => <QueryWorkspace route={pageRoute} router={routerMock(pageRoute)} deps={pageDeps} />);
    try {
      await vi.waitFor(() => expect(pRoot.textContent).toContain("Guide"));
      expect(spy).not.toHaveBeenCalled();
      expect(pRoot.textContent).toContain("visible warning");
      expect(pRoot.textContent).not.toContain("must stay hidden");
      expect(pRoot.textContent).toContain("raw-clause");
    } finally {
      pDispose();
    }

    // Both families (pages before blocks, independent truncations, fresh prefix).
    spy.mockClear();
    const bothRoute: QueryRoute = {
      kind: "query",
      id: "ws-both",
      sourceKind: "dsl",
      source: "{{tine-query @block}}",
      presentation: "search",
      resultKinds: PAGES_AND_BLOCKS,
    };
    const blockAnswer: QueryResult = {
      anchor: "block",
      groups: [{
        page: "Work",
        kind: "page",
        format: "md",
        blocks: [{ id: "b1", raw: "TODO Ship", properties: [], children: [], collapsed: false, breadcrumb: [] }], ...readNow(),
      }],
      diagnostics: [],
      report: { ran: [], ignored: [], supported: true },
      total: 1,
      exceeded: true,
    };
    const twinPageAnswer: QueryResult = {
      anchor: "page",
      pages: [{ name: "IndexPage", kind: "page", path: "pages/IndexPage.md", properties: [] }],
      diagnostics: [],
      report: { ran: [], ignored: [], supported: true },
      total: 1,
      exceeded: false,
    };
    const bothDeps = makeWorkspaceDeps({
      queryRun: vi.fn((q: Query) => answerRead(async () => ({ rev: q.anchor === "page" ? "9" : "8", answer: q.anchor === "page" ? twinPageAnswer : blockAnswer }))),
    });
    // bothFamilies re-anchors through backend().printQuery / parseQuery / queryRun.
    vi.spyOn(backend(), "printQuery").mockResolvedValue("@page");
    vi.spyOn(backend(), "parseQuery").mockResolvedValue({
      query: { anchor: "page", filter: { kind: "true" }, diagnostics: [], source: { kind: "tql", original: "@page" } },
      view: {},
    });
    vi.spyOn(backend(), "queryRun").mockImplementation(async (q) => ({
      rev: q.anchor === "page" ? "9" : "8",
      answer: q.anchor === "page" ? twinPageAnswer : blockAnswer,
    }));
    bumpGraphEpoch();
    const { root: bRoot, dispose: bDispose } = mount(() => <QueryWorkspace route={bothRoute} router={routerMock(bothRoute)} deps={bothDeps} />);
    try {
      await vi.waitFor(() => expect(bRoot.textContent).toContain("Ship"));
      expect(bRoot.textContent).toContain("IndexPage");
      expect(spy.mock.calls.length).toBeGreaterThanOrEqual(1);
      for (const call of spy.mock.calls) {
        expect(call[1]).toBe("workspace");
        // Prefix contains the mapped page hit before dslBlockHits appends block hits.
        expect(call[2]?.[0]).toMatchObject({
          entity: "page",
          display_text: "IndexPage",
          score: 0,
          page: { name: "IndexPage", kind: "page", path: "pages/IndexPage.md", date_key: null },
        });
      }
    } finally {
      bDispose();
    }

    // Empty explained query populates lazy explanation branch when toggled.
    spy.mockClear();
    const emptyRoute: QueryRoute = {
      kind: "query",
      id: "ws-empty",
      sourceKind: "dsl",
      source: "{{tine-query @block}}",
      presentation: "search",
    };
    const explainResult: ExplainEmptyResult = {
      rows: [{ conjunct: "task = TODO", alone: 5, without: 2 }],
      diagnostics: [],
      report: { ran: [], ignored: [], supported: true },
    };
    const emptyDeps = makeWorkspaceDeps({
      queryRun: vi.fn(async () => ({
        rev: "10",
        answer: { anchor: "block" as const, groups: [], diagnostics: [], report: { ran: [], ignored: [], supported: true }, total: 0, exceeded: false },
      })),
      queryExplainEmpty: vi.fn(async () => explainResult),
    });
    bumpGraphEpoch();
    const { root: eRoot, dispose: eDispose } = mount(() => <QueryWorkspace route={emptyRoute} router={routerMock(emptyRoute)} deps={emptyDeps} />);
    try {
      await vi.waitFor(() => expect(eRoot.querySelector(".query-explain-toggle")).not.toBeNull());
      expect(emptyDeps.queryExplainEmpty).not.toHaveBeenCalled();
      (eRoot.querySelector(".query-explain-toggle") as HTMLButtonElement).click();
      await vi.waitFor(() => expect(eRoot.textContent).toContain("task = TODO"));
      expect(emptyDeps.queryExplainEmpty).toHaveBeenCalled();
    } finally {
      eDispose();
    }
  });
});
