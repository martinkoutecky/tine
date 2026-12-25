// Ported from master src/components/QueryMacro.currentPage.test.tsx.
import { blockNow, pageNow, readNow } from "../tests/shownNow.test.support";
import { fromRow } from "../names";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { JSX } from "solid-js";
import { Block } from "../render/BlockView";
import { QueryMacro } from "./QueryMacro";
import { initParser } from "../text/parse";
import { backend } from "../interface/backend";
import { resetSharedQueryResultsForTests } from "./queryResultCache";
import { resetStore } from "../document";
import { doc, setDoc, type FeedPage, type Node as StoreNode } from "../document/model";
import { current as currentRouter } from "../navigation";
import { resetPaneLayoutToSingle } from "../navigation/panes";
import type { QueryExecution } from "../interface/ipc.gen";
import type { RefGroup } from "../types";
import { queryMacroExtent } from "../text/queryMacro";
import { backendReadsQueries, blockRunResult, type QueryReading } from "../tests/queryReadingsTestkit";
import type { Query, QueryResult } from "./queryIr";
import { setGraphMeta } from "../graphSession";
import { journalTitle } from "../journal";
import { closeQueryExport, queryExportRequest } from "../ui";
import { OpeningText } from "../render/OpeningText";
import { AstBody } from "../render/body";
import { PublishedQueryLimitError } from "../interface/publishedGraphRpc";

// GH #301 (approved): a query whose text explicitly carries `<% current page %>`
// binds that marker to the FOCUSED pane's route page and re-runs when that page
// changes. Everything else stays exactly as today: authoring text untouched,
// no rerun for marker-less queries, coalesced on same-page transitions, and a
// stale asynchronous result must never overwrite the latest page's result.

let disposeKeys: (() => void) | null = null;
beforeAll(async () => {
  await initParser();
  disposeKeys = null;
});

afterEach(() => {
  disposeKeys?.();
  vi.restoreAllMocks();
  resetSharedQueryResultsForTests();
  resetStore();
  closeQueryExport();
  setGraphMeta(null);
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });
  localStorage.clear();
  document.body.innerHTML = "";
  document.head.querySelector('meta[name="tine-published"]')?.remove();
});

function mount(node: () => JSX.Element): { root: HTMLDivElement; dispose: () => void } {
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(node, root);
  return { root, dispose };
}

function page(roots: string[]): FeedPage {
  return { name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots, format: "md", readOnly: false, guide: false, ...pageNow() };
}

function node(id: string, raw: string, parent: string | null, children: string[] = []): StoreNode {
  return { id, raw, collapsed: false, parent, page: "Sheet", children, ...blockNow() };
}

/** The pages this file navigates between. The dyvar is substituted in the TEXT
 *  and the substituted text gets its OWN parse (§4.4 is about `?current-page`;
 *  `<% current page %>` is a text variable), so the engine is asked to read the
 *  substituted argument too — and a declared reading must exist for each. */
const FOCUS_PAGES = ["Focus A", "Focus B", "Later Page"];

function loadQueryDoc(queryRaw: string, kind?: "advanced") {
  // Whether a `{{query …}}` holds datalog is the ENGINE's reading of the text,
  // not a regex over it (§7.1), so a test that wants the advanced path says so.
  const argument = queryMacroExtent(queryRaw)?.argument ?? "";
  const token = "<% current page %>";
  const at = argument.indexOf(token);
  if (kind || at >= 0) {
    const readings: Record<string, QueryReading> = {
      [argument]: {
        form: argument, kind,
        current_page_tokens: at < 0 ? undefined : [[at, at + token.length]],
        current_page_input: argument.includes(":inputs [:current-page]"),
      },
    };
    for (const name of at >= 0 ? FOCUS_PAGES : []) {
      const substituted = argument.replace(token, `[[${name}]]`);
      readings[substituted] = { form: substituted, kind };
    }
    backendReadsQueries(readings);
  }
  setDoc({
    byId: {
      query: node("query", queryRaw, null),
      todo: node("todo", "TODO Body", null),
      rowA: node("rowA", "RowA-Presented", null),
      rowB: node("rowB", "RowB-Presented", null),
    },
    pages: [page(["query", "todo"])],
    feed: ["Sheet"],
    loaded: true,
  });
}

/** The text the engine was asked to run — `source.original`, which for a
 *  substituted dyvar is the substituted argument the execution re-parsed. */
function ranText(call: [Query, ...unknown[]] | undefined): string {
  const source = call?.[0].source;
  return source && source.kind !== "builder" ? source.original : "";
}

function groupsFor(...ids: string[]): RefGroup[] {
  return [{
    page: "Sheet",
    kind: "page",
    blocks: ids.map((id) => ({ id, raw: doc.byId[id]?.raw ?? id, collapsed: false, children: [] })), ...readNow(),
  }];
}

function searchFor(id: "rowA" | "rowB"): QueryExecution {
  return {
    hits: [{
      entity: "block",
      page: "Sheet",
      kind: "page",
      block: { id, raw: doc.byId[id].raw, collapsed: false, children: [], breadcrumb: [] },
      is_comment: false, score: 0, match_class: "body_evidence", path: "pages/Sheet.md", display_text: doc.byId[id].raw,
      evidence: [],
    }],
    diagnostics: [],
    explanation: { branches: [] },
    has_more: { pages: false, blocks: false }, cancelled: false,
  };
}

function tick(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

async function settle(): Promise<void> {
  await tick();
  await tick();
  await tick();
}

describe("query `<% current page %>` dispatch to the focused pane (GH #301)", () => {
  it("binds a read-only query to the currentPage supplied by BEGIN_QUERY", async () => {
    loadQueryDoc("{{query (task TODO)}}");
    const run = vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groupsFor("todo")) });
    const { dispose } = mount(() => <QueryMacro body="query (task TODO)" currentPage="Embedded" />);
    try {
      await vi.waitFor(() => expect(run).toHaveBeenCalled());
      expect(run.mock.calls[0][2]).toEqual({ current_page: "Embedded", day: expect.any(Number) });
    } finally {
      dispose();
    }
  });
  it("substitutes the focused page at execution time, keeps the authored text literal, and re-runs on navigation — coalescing identical transitions", async () => {
    loadQueryDoc("{{query (and (page <% current page %>) (task TODO))}}");
    const runQuery = vi
      .spyOn(backend(), "queryRun")
      .mockImplementation(async () => ({ rev: "0", answer: blockRunResult(groupsFor("todo")) }));
    currentRouter().openPageTarget(fromRow({ name: "Focus A", pageKind: "page" }));
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await settle();
      const callsA = runQuery.mock.calls.map(ranText);
      expect(callsA).toHaveLength(1);
      expect(callsA[0]).toContain("[[Focus A]]");
      expect(callsA[0]).not.toContain("<%");
      // Authoring text keeps the literal dyvar (execution-only substitution).
      expect(doc.byId.query.raw).toContain("<% current page %>");
      await vi.waitFor(() => expect(root.textContent).toContain("TODO Body")); // result presented

      currentRouter().openPageTarget(fromRow({ name: "Focus B", pageKind: "page" }));
      await settle();
      const callsB = runQuery.mock.calls.map(ranText);
      expect(callsB).toHaveLength(2);
      expect(callsB[1]).toContain("[[Focus B]]");
      await vi.waitFor(() => expect(root.textContent).toContain("TODO Body"));

      // Same-page "navigation" (block anchor / reopen): no rerun.
      currentRouter().openPageTarget(fromRow({ name: "Focus B", pageKind: "page" }));
      await settle();
      expect(runQuery).toHaveBeenCalledTimes(2);
    } finally {
      dispose();
    }
  });

  it("does NOT rerun a marker-less query on navigation (no global rerun)", async () => {
    loadQueryDoc("{{query (task TODO)}}");
    const runQuery = vi
      .spyOn(backend(), "queryRun")
      .mockImplementation(async () => ({ rev: "0", answer: blockRunResult(groupsFor("plain")) }));
    currentRouter().openPageTarget(fromRow({ name: "Focus A", pageKind: "page" }));
    const { dispose } = mount(() => <Block id="query" />);
    try {
      await settle();
      currentRouter().openPageTarget(fromRow({ name: "Focus B", pageKind: "page" }));
      await settle();
      expect(runQuery).toHaveBeenCalledTimes(1);
    } finally {
      dispose();
    }
  });

  it("reviews a focused-page query without sending its bound text to the export", async () => {
    const argument = "(and (task TODO) (not <% current page %>))";
    loadQueryDoc(`{{query ${argument}}}`);
    const run = vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groupsFor("todo")) });
    currentRouter().openPageTarget(fromRow({ name: "Focus A", pageKind: "page" }));
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.textContent).toContain("TODO Body"));
      expect(ranText(run.mock.calls.at(-1))).toContain("[[Focus A]]");
      root.querySelector<HTMLElement>(".qc-actions summary")!.click();
      await vi.waitFor(() => expect(document.querySelector(".qc-menu")).not.toBeNull());
      [...document.querySelectorAll<HTMLButtonElement>(".qc-menu button")]
        .find(button => button.textContent === "Export…")!.click();
      expect(queryExportRequest()).toMatchObject({ argument, textualCurrentPage: "Focus A", currentPage: "Sheet" });
    } finally {
      dispose();
    }
  });

  it("advanced queries substitute at execution too, while its owner-page param stays the query block's page (the :query-page binding)", async () => {
    loadQueryDoc("{{query [:find (pull ?b [*]) :in $ ?cp :where [?b :block/refs ?cp]] :inputs [<% current page %>]}}", "advanced");
    const runQuery = vi
      .spyOn(backend(), "queryRun")
      .mockImplementation(async () => ({ rev: "0", answer: blockRunResult(groupsFor("todo")) }));
    currentRouter().openPageTarget(fromRow({ name: "Focus A", pageKind: "page" }));
    const { dispose } = mount(() => <Block id="query" />);
    try {
      await settle();
      const calls = runQuery.mock.calls;
      expect(calls).toHaveLength(1);
      expect(ranText(calls[0])).toContain("[[Focus A]]");
      expect(ranText(calls[0])).not.toContain("<%");
      // The execution context still binds the OWNER page: this form has no
      // `:inputs [:current-page]`, so it is not a focused-pane query (§4.4).
      expect(calls[0][2]).toEqual({ current_page: "Sheet", day: expect.any(Number) });
    } finally {
      dispose();
    }
  });

  it("binds an advanced :inputs [:current-page] query to the focused pane and reruns only for a new focused page", async () => {
    loadQueryDoc("{{query [:find (pull ?b [*]) :in $ ?current-page :where [?p :block/name ?current-page] [?b :block/refs ?p]] :inputs [:current-page]}}", "advanced");
    const runQuery = vi
      .spyOn(backend(), "queryRun")
      .mockResolvedValue({ rev: "0", answer: blockRunResult(groupsFor("todo"), { ran: ["current-page-ref"] }) });
    currentRouter().openPageTarget(fromRow({ name: "Focus A", pageKind: "page" }));
    const { dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() =>
        expect(runQuery.mock.calls.at(-1)?.[2]).toEqual({ current_page: "Focus A", day: expect.any(Number) })
      );
      const callsOnA = runQuery.mock.calls.length;

      currentRouter().openPageTarget(fromRow({ name: "Focus B", pageKind: "page" }));
      await vi.waitFor(() =>
        expect(runQuery.mock.calls.at(-1)?.[2]).toEqual({ current_page: "Focus B", day: expect.any(Number) })
      );
      expect(runQuery.mock.calls.length).toBeGreaterThan(callsOnA);
      const callsOnB = runQuery.mock.calls.length;

      currentRouter().openPageTarget(fromRow({ name: "Focus B", pageKind: "page" }));
      await settle();
      expect(runQuery).toHaveBeenCalledTimes(callsOnB);
    } finally {
      dispose();
    }
  });

  it("binds a typed current-page input to home, then today, when the focused route is journals", async () => {
    loadQueryDoc("{{query [:find (pull ?b [*]) :in $ ?current-page :where [?p :block/name ?current-page] [?b :block/refs ?p]] :inputs [:current-page]}}", "advanced");
    setGraphMeta({ root: "/tmp/current-page-home", default_home: "Home" } as Parameters<typeof setGraphMeta>[0]);
    const runQuery = vi.spyOn(backend(), "queryRun")
      .mockResolvedValue({ rev: "0", answer: blockRunResult(groupsFor("todo"), { ran: ["current-page-ref"] }) });
    const { dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(runQuery.mock.calls.at(-1)?.[2]).toEqual({ current_page: "Home", day: expect.any(Number) }));
      setGraphMeta({ root: "/tmp/current-page-home", default_home: null } as Parameters<typeof setGraphMeta>[0]);
      await vi.waitFor(() => expect(runQuery.mock.calls.at(-1)?.[2]).toEqual({ current_page: journalTitle(new Date()), day: expect.any(Number) }));
    } finally { dispose(); }
  });

  it("passes a complete advanced map and focused page to the live query engine", async () => {
    const argument = '{:query [:find (pull ?b [*]) :in $ ?current-page :where [?p :block/name ?current-page] [?b :block/refs ?p] [?b :block/marker "TODO"]] :inputs [:current-page]}';
    loadQueryDoc(`{{query ${argument}}}`, "advanced");
    const rows: RefGroup[] = [{
      page: "Second", kind: "page",
      blocks: [{ id: "second-hit", raw: "TODO from second [[Public]]", collapsed: false, children: [] }], ...readNow(),
    }];
    const run = vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(rows, { ran: ["current-page-ref", "marker"] }) });
    currentRouter().openPageTarget(fromRow({ name: "Public", pageKind: "page" }));
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.textContent).toContain("from second"));
      expect(backend().parseQuery).toHaveBeenCalledWith(argument, "macro_query", []);
      expect(ranText(run.mock.calls.at(-1))).toBe(argument);
      expect(run.mock.calls.at(-1)?.[2]).toEqual({ current_page: "Public", day: expect.any(Number) });
      expect(root.textContent).not.toContain("No matching blocks");
    } finally { dispose(); }
  });

  it("keeps an advanced query without the live keyword owner-bound and navigation-independent", async () => {
    loadQueryDoc('{{query {:query [:find (pull ?b [*]) :where (task ?b "TODO")] :inputs ["example :current-page"]}}}', "advanced");
    const runQuery = vi
      .spyOn(backend(), "queryRun")
      .mockResolvedValue({ rev: "0", answer: blockRunResult(groupsFor("todo"), { ran: ["task"] }) });
    currentRouter().openPageTarget(fromRow({ name: "Focus A", pageKind: "page" }));
    const { dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(runQuery).toHaveBeenCalled());
      expect(runQuery.mock.calls.every((call) => call[2]?.current_page === "Sheet")).toBe(true);
      const calls = runQuery.mock.calls.length;
      currentRouter().openPageTarget(fromRow({ name: "Focus B", pageKind: "page" }));
      await settle();
      expect(runQuery).toHaveBeenCalledTimes(calls);
    } finally {
      dispose();
    }
  });

  it("a stale async result from the previous page never overwrites the latest page's result", async () => {
    loadQueryDoc("{{query (and (page <% current page %>) (task TODO))}}");
    const deferred = new Map<string, (groups: RefGroup[]) => void>();
    const runQuery = vi.spyOn(backend(), "queryRun").mockImplementation(
      (query: Query) =>
        new Promise<QueryResult>((resolve) => {
          deferred.set(ranText([query]), (groups) => resolve(blockRunResult(groups)));
        }).then(answer => ({ rev: "0", answer })),
    );
    currentRouter().openPageTarget(fromRow({ name: "Focus A", pageKind: "page" }));
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(runQuery).toHaveBeenCalledTimes(1), { timeout: 2000 });
      currentRouter().openPageTarget(fromRow({ name: "Focus B", pageKind: "page" }));
      await vi.waitFor(() => expect(runQuery).toHaveBeenCalledTimes(2), { timeout: 2000 });
      // The latest page's fetch resolves FIRST; the stale fetch resolves after.
      deferred.get(ranText(runQuery.mock.calls[1]))!(groupsFor("rowB"));
      await settle();
      deferred.get(ranText(runQuery.mock.calls[0]))!(groupsFor("rowA"));
      await settle();
      expect(root.textContent).toContain("RowB-Presented");
      expect(root.textContent).not.toContain("RowA-Presented");
    } finally {
      dispose();
    }
  });

  it("hides the previous page's landed rows while the new page's answer is pending", async () => {
    loadQueryDoc("{{query (and (page <% current page %>) (task TODO))}}");
    let landB: ((result: QueryResult) => void) | undefined;
    const runQuery = vi.spyOn(backend(), "queryRun").mockImplementation(async (query: Query) => {
      if (ranText([query]).includes("Focus A")) return { rev: "0", answer: blockRunResult(groupsFor("rowA")) };
      return new Promise<QueryResult>((resolve) => { landB = resolve; }).then(answer => ({ rev: "0", answer }));
    });
    currentRouter().openPageTarget(fromRow({ name: "Focus A", pageKind: "page" }));
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.textContent).toContain("RowA-Presented"));
      currentRouter().openPageTarget(fromRow({ name: "Focus B", pageKind: "page" }));
      await vi.waitFor(() => expect(runQuery).toHaveBeenCalledTimes(2));
      expect(root.textContent).not.toContain("RowA-Presented");
      expect(root.textContent).toContain("Loading query results");
      landB!(blockRunResult(groupsFor("rowB")));
      await vi.waitFor(() => expect(root.textContent).toContain("RowB-Presented"));
    } finally {
      dispose();
    }
  });

  it("a stale friendly-search completion cannot overwrite the latest search presentation", async () => {
    loadQueryDoc('{{query (search "<% current page %>")}}\ntine.view:: search');
    const deferred = new Map<string, (result: QueryExecution) => void>();
    const runGraphSearch = vi.spyOn(backend(), "runGraphSearch").mockImplementation(
      (query: string) => new Promise<QueryExecution>((resolve) => deferred.set(query, resolve)).then(answer => ({ rev: "0", answer })),
    );
    currentRouter().openPageTarget(fromRow({ name: "Focus A", pageKind: "page" }));
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(runGraphSearch).toHaveBeenCalledTimes(1));
      currentRouter().openPageTarget(fromRow({ name: "Focus B", pageKind: "page" }));
      await vi.waitFor(() => expect(runGraphSearch).toHaveBeenCalledTimes(2));
      deferred.get(String(runGraphSearch.mock.calls[1][0]))!(searchFor("rowB"));
      await settle();
      deferred.get(String(runGraphSearch.mock.calls[0][0]))!(searchFor("rowA"));
      await settle();
      expect(root.textContent).toContain("RowB-Presented");
      expect(root.textContent).not.toContain("RowA-Presented");
    } finally {
      dispose();
    }
  });

  it("with no page in the focused route (the journals feed), the dyvar is left alone verbatim", async () => {
    loadQueryDoc("{{query (and (page <% current page %>) (task TODO))}}");
    const runQuery = vi
      .spyOn(backend(), "queryRun")
      .mockImplementation(async (query: Query) => ({ rev: "0", answer: blockRunResult(groupsFor(ranText([query]))) }));
    // route starts at journals: no focused page.
    expect(currentRouter().route().kind).toBe("journals");
    const { dispose } = mount(() => <Block id="query" />);
    try {
      await settle();
      const calls = runQuery.mock.calls.map(ranText);
      expect(calls).toHaveLength(1);
      expect(calls[0]).toContain("<% current page %>");
      // Navigating from journals to a real page NOW makes it live.
      currentRouter().openPageTarget(fromRow({ name: "Later Page", pageKind: "page" }));
      await settle();
      expect(runQuery).toHaveBeenCalledTimes(2);
      expect(ranText(runQuery.mock.calls[1])).toContain("[[Later Page]]");
    } finally {
      dispose();
    }
  });


  // master's two "in a published export" tests are n/a: og has no published
  // query export (publish-query Stage 2 / ADR 0065 is master-only).

  it("outside an export, the sample note is not rendered (the builder sentence carries the sample)", async () => {
    loadQueryDoc("{{query (task TODO)}}");
    const argument = queryMacroExtent("{{query (task TODO)}}")?.argument ?? "";
    backendReadsQueries({ [argument]: { form: argument, view: { view: "list", sample: 1 } } });
    vi.spyOn(backend(), "queryRun").mockImplementation(async () => ({ rev: "0", answer: blockRunResult(groupsFor("todo")) }));
    currentRouter().openPageTarget(fromRow({ name: "Focus A", pageKind: "page" }));
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.textContent).toContain("TODO Body"));
      expect(root.querySelector(".query-sample-note")).toBeNull();
    } finally {
      dispose();
    }
  });
});

it("reports a share's query limit at opening and expanded macro locations", async () => {
  const parse = vi.spyOn(backend(), "parseQuery").mockRejectedValue(new PublishedQueryLimitError());
  const run = vi.spyOn(backend(), "queryRun");
  const meta = document.createElement("meta");
  meta.name = "tine-published";
  meta.content = "quick-share:2";
  document.head.append(meta);
  const raw = "#+BEGIN_QUERY\n{:query (task TODO)}\n#+END_QUERY";
  setGraphMeta({ root: "Share", macros: {
    outer: "{{inner}}", inner: "{{query (task TODO)}}", container: raw,
  } } as unknown as Parameters<typeof setGraphMeta>[0]);
  const { root, dispose } = mount(() => <>
    <OpeningText raw={raw} format="md" pageKey="opening" />
    <AstBody blockId="expansions" raw="{{outer}} {{outer}} {{container}}" format="md" />
  </>);
  try {
    await vi.waitFor(() => expect(root.querySelectorAll(".query-unsupported[role=alert]")).toHaveLength(4));
    expect(root.textContent).toContain("This share can run queries at up to 256 locations");
    expect(new Set(parse.mock.calls.map(call => call[3])).size).toBe(4);
    expect(run).not.toHaveBeenCalled();
  } finally {
    dispose();
  }
});

// master's "a query block over a failed index (GH #594)" is X-class: og has no
// query index to fail.
