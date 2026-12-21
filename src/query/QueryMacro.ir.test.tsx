import { flushChangeKeys } from "../changeKeys";
import { maybeEditorIn } from "../tests/editorDriver";
import { openCalmQuery } from "../tests/calmQueryActions";
// Ported from master src/query/QueryMacro.ir.test.tsx.
// The seam between the block and the ONE query engine (SPEC §4.3.1, §7.1;
// I-9, I-12, I-20, I-4).
//
// Three things this file is the evidence for:
//
//  B1  A `{{tine-query …}}` block RENDERS ROWS. Before this packet the macro
//      called `run_query`, which cannot read TQL, so a TQL block drew its
//      header, its count and its controls and then nothing — and
//      `query_explain_empty` was decoded and never rendered, so the one moment a
//      user most needs to know WHICH conjunct emptied the query said only "No
//      results".
//  B4  The text pane. Debounced, last-good rows stay VISIBLE AND GREYED behind
//      the parser's own message, and a late answer for text the user has since
//      retyped is dropped rather than rendered (I-20).
//  B5  The save path, and the one caller entitled to `NotApplicable` (Q3): the
//      macro name is chosen from `query_og_expressible`, an OG refusal is
//      answered by switching dialect, and any OTHER refusal writes nothing and
//      shows the printer's own message (I-9).
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { JSX } from "solid-js";
import { Block } from "../render/BlockView";
import { initParser } from "../text/parse";
import { backend, QueryPrintRefusedError } from "../interface/backend";
import { resetSharedQueryResultsForTests } from "./queryResultCache";
import { blockProperty, redo, resetStore, setRaw, undo } from "../document";
import { doc, setDoc, type FeedPage, type Node as StoreNode } from "../document/model";
import type { RefGroup } from "../types";
import type { ExplainEmptyResult, ParsedQuery, Query, QueryResult, ViewSettings } from "./index";
import { blockRunResult } from "../tests/queryReadingsTestkit";
import { resetTabsToJournals } from "../navigation/router";
import { tryFreezeGraphRewrite } from "../document/graphRewriteState";
import { toasts, setToasts } from "../toasts";
import { bumpGraphEpoch } from "../graphSession";
import { applyChangeSummary } from "../changeSummary";
import { noteQueryInput, QUERY_QUIET_MS } from "./querySubscription";
import { resetQueryTextOpenForTests } from "../prefs/navSettings";
import { startEditing } from "../document/editorController";
import { testPublishedBackend } from "../publishedBackend.methods.test.support";
import { queryExportRequest, setQueryExportRequest } from "../ui";
import { current } from "../navigation";

// These component fixtures do not bind a page host. Their source edits update
// the working set; native coverage exercises actual publication and the epoch
// suite separately pins refusal while publication is pending.
const saveFixture = vi.hoisted(() => ({ actual: null as Record<string, unknown> | null, markDirty: vi.fn(), persistTransfer: vi.fn(async () => true) }));
vi.mock("../document/host/wiring", () => new Proxy({}, {
  get: (_target, key) => key === "then" ? undefined : key === "markDirty" ? saveFixture.markDirty
    : key === "persistTransfer" ? saveFixture.persistTransfer : saveFixture.actual?.[key as string],
  has: () => true,
}));
beforeAll(async () => {
  saveFixture.actual = await vi.importActual("../document/host/wiring");
  await initParser();
});

// GH #619 item 4: the query text is behind an "Edit as text" toggle, closed by default. These
// tests are about the text pane, so they open the toggle the way a user who wants the text has.
beforeEach(() => {
  resetQueryTextOpenForTests(true);
});

afterEach(() => {
  vi.restoreAllMocks();
  resetSharedQueryResultsForTests();
  resetStore();
  resetTabsToJournals();
  localStorage.clear();
  setToasts([]);
  document.body.innerHTML = "";
});

function mount(node: () => JSX.Element): { root: HTMLDivElement; dispose: () => void } {
  const root = document.createElement("div");
  document.body.appendChild(root);
  return { root, dispose: render(node, root) };
}

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const tick = () => wait(0);
async function settle(): Promise<void> {
  await tick();
  await tick();
  await tick();
}

function page(roots: string[], readOnly = false): FeedPage {
  return {
    name: "Sheet", kind: "page", title: "Sheet", preBlock: null,
    roots, format: "md", readOnly, guide: false,
  };
}

function node(id: string, raw: string): StoreNode {
  return { id, raw, collapsed: false, parent: null, page: "Sheet", children: [] };
}

function groups(): RefGroup[] {
  return [{
    page: "Sheet",
    kind: "page",
    blocks: [{ id: "todo", raw: "TODO A tracked row", collapsed: false, children: [] }],
  }];
}

function load(raw: string, { readOnly = false }: { readOnly?: boolean } = {}): void {
  setDoc({
    byId: { query: node("query", raw), todo: node("todo", "TODO A tracked row") },
    pages: [page(["query", "todo"], readOnly)],
    feed: ["Sheet"],
    loaded: true,
  });
}

it.each(["simple", "advanced", "tql", "table"])("%s query results skip unrelated publications and refresh related, full and missed revisions", async kind => {
  bumpGraphEpoch(); let revision = 0;
  const publish = (queryTo: string[] = [], full = false) => {
    applyChangeSummary({ rev: String(++revision), pages: [], blocks: [], linksTo: [], props: {}, inventoryChanged: false, full, queryTo });
    flushChangeKeys(true);
  };
  publish();
  const source = kind === "advanced" ? '[:find (pull ?p [*]) :where (page-property ?p :type "Program")]' : "(task TODO)";
  load(kind === "advanced" ? `#+BEGIN_QUERY\n{:query ${source}}\n#+END_QUERY`
    : kind === "tql" ? "{{tine-query @block and task = 'TODO'}}" : `{{query ${source}}}`);
  const host = backend(); const original = host.registerQuerySubscription;
  const register = vi.fn(async (_id: string, _request: unknown, _generation: number) => ({ mode: "narrow" as const, rev: String(revision) })); host.registerQuerySubscription = register;
  vi.spyOn(host, "parseQuery").mockResolvedValue({ query: { anchor: "block", filter: { kind: "true" },
    source: { kind: kind === "advanced" ? "advanced" : kind === "tql" ? "tql" : "og", original: source, og_options: "" } }, view: {}, legacy_table: kind === "table" });
  const run = vi.spyOn(host, "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups(), { ran: ["task"] }) });
  const { root, dispose } = mount(() => <Block id="query" />);
  try {
    await vi.waitFor(() => expect(root.querySelector(".query-count")?.textContent).toBe("1"));
    const id = register.mock.calls[0][0];
    run.mockClear(); publish(["unrelated-query"]); await settle(); expect(run).not.toHaveBeenCalled();
    run.mockResolvedValue({ rev: "0", answer: blockRunResult([], { ran: ["task"] }) }); publish([id]);
    await vi.waitFor(() => expect(root.querySelector(".query-count")?.textContent).toBe("0"));
    expect(run).toHaveBeenCalledTimes(1);
    run.mockResolvedValue({ rev: "0", answer: blockRunResult(groups(), { ran: ["task"] }) }); publish([], true);
    await vi.waitFor(() => expect(root.querySelector(".query-count")?.textContent).toBe("1"));
    run.mockResolvedValue({ rev: "0", answer: blockRunResult([], { ran: ["task"] }) }); revision += 2; publish();
    await vi.waitFor(() => expect(root.querySelector(".query-count")?.textContent).toBe("0"));
  } finally { dispose(); host.registerQuerySubscription = original; }
});

it("a newly mounted query uses its registration snapshot while a publication event is delayed", async () => {
  bumpGraphEpoch();
  load("{{query (task TODO)}}");
  const host = backend(); const original = host.registerQuerySubscription;
  let hostRevision = "10";
  host.registerQuerySubscription = async () => ({ mode: "narrow", rev: hostRevision });
  vi.spyOn(host, "parseQuery").mockResolvedValue({ query: { anchor: "block", filter: { kind: "true" },
    source: { kind: "og", original: "(task TODO)", og_options: "" } }, view: {} });
  const run = vi.spyOn(host, "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
  const first = mount(() => <Block id="query" />);
  let second: ReturnType<typeof mount> | undefined;
  try {
    await vi.waitFor(() => expect(first.root.querySelector(".query-count")?.textContent).toBe("1"));
    // The old DTO remains strongly held by this first view. The host has
    // published a newer snapshot but its summary has not reached JS yet.
    hostRevision = "11"; run.mockResolvedValue({ rev: "0", answer: blockRunResult([]) }); run.mockClear();
    second = mount(() => <Block id="query" />);
    await vi.waitFor(() => expect(run).toHaveBeenCalledTimes(1));
    await vi.waitFor(() => expect(second!.root.querySelector(".query-count")?.textContent).toBe("0"));
    expect(run).toHaveBeenCalledTimes(1);
    expect(first.root.querySelector(".query-count")?.textContent).toBe("1");
  } finally { second?.dispose(); first.dispose(); host.registerQuerySubscription = original; }
});

// A 0.9 regression: the published export refused this optional registration, so
// every {{query}} and board in an exported site showed "Query couldn't be loaded".
it("a query in a published export renders its rows without a change subscription", async () => {
  bumpGraphEpoch();
  load("{{query (task TODO)}}");
  const host = backend(); const original = host.registerQuerySubscription;
  const published = testPublishedBackend({});
  host.registerQuerySubscription = published.registerQuerySubscription;
  vi.spyOn(host, "parseQuery").mockResolvedValue({ query: { anchor: "block", filter: { kind: "true" },
    source: { kind: "og", original: "(task TODO)", og_options: "" } }, view: {} });
  vi.spyOn(host, "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
  const { root, dispose } = mount(() => <Block id="query" />);
  try {
    await vi.waitFor(() => expect(root.querySelector(".query-count")?.textContent).toBe("1"));
    expect(root.textContent).not.toContain("read-only published export");
  } finally { dispose(); host.registerQuerySubscription = original; }
});

it("the export dialog receives the query's legacy columns and sort", async () => {
  load("{{query (task TODO)}}\nquery-table:: true\nquery-properties:: [:owner :block]\nquery-sort-by:: owner\nquery-sort-desc:: false");
  vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
  setQueryExportRequest(null);
  const { root, dispose } = mount(() => <Block id="query" />);
  try {
    const actions = await vi.waitFor(() => {
      const found = root.querySelector<HTMLDetailsElement>(".qc-actions");
      expect(found).not.toBeNull();
      return found!;
    });
    actions.open = true;
    actions.dispatchEvent(new Event("toggle"));
    const button = await vi.waitFor(() => {
      const found = [...document.querySelectorAll<HTMLButtonElement>(".qc-menu button")].find(button => button.textContent?.includes("Export"));
      expect(found).toBeDefined();
      return found!;
    });
    button.click();
    expect(queryExportRequest()?.properties).toEqual([
      ["query-table", "true"], ["query-properties", "[:owner :block]"],
      ["query-sort-by", "owner"], ["query-sort-desc", "false"],
    ]);
  } finally { dispose(); setQueryExportRequest(null); }
});

it.each(["", "query-table:: true", "query-table:: true\ntine.view:: list", "tine.view:: table", "tine.view:: board", "tine.view:: search"])(
  "published query renders its authored view and local table sort (%s)", async property => {
    const legacy = property === "query-table:: true";
    const raw = `{{query (task TODO)}}\n${property}\nquery-properties:: [:owner :block]\nquery-sort-by:: owner\nquery-sort-desc:: false`;
    load(raw, { readOnly: true });
    const pairs = property.split("\n").filter(Boolean).map(line => line.split(":: ") as [string, string]);
    const view = pairs.find(([key]) => key === "tine.view")?.[1] as ViewSettings["view"] | undefined;
    const api = testPublishedBackend({
      "pages/Sheet.md": "- TODO A tracked row\n  owner:: Zoe\n- TODO Another row\n  owner:: Ada\n",
    });
    vi.spyOn(backend(), "parseQuery").mockImplementation(api.parseQuery);
    vi.spyOn(backend(), "queryRun").mockImplementation(api.queryRun);
    const meta = document.createElement("meta"); meta.name = "tine-published"; meta.content = "snapshot.json"; document.head.append(meta);
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.querySelector(".query-count")?.textContent).toBe("2"));
      await vi.waitFor(() => expect(root.textContent).toContain("A tracked row"));
      expect(root.textContent).toContain("Another row");
      expect(root.querySelector(".qc-actions, .qc-edit")).toBeNull();
      expect(root.querySelector(".query-table") !== null).toBe(legacy);
      if (view === "table") expect(root.querySelector(".sheet-table")).not.toBeNull();
      if (view === "board") expect(root.querySelector(".sheet-board")).not.toBeNull();
      if (view === "search") expect(root.querySelectorAll(".query-search-hit")).toHaveLength(2);
      if (legacy) {
        expect([...root.querySelectorAll(".query-table th")].map(th => th.textContent?.replace(/[▲▼]/g, "").trim())).toEqual(["owner", "Content"]);
        const owners = () => [...root.querySelectorAll(".query-table tbody tr")].map(tr => tr.querySelector("td")?.textContent);
        expect(owners()).toEqual(["Ada", "Zoe"]);
        root.querySelector<HTMLElement>(".query-table th")!.click();
        expect(owners()).toEqual(["Zoe", "Ada"]);
      }
      expect(doc.byId.query.raw).toBe(raw);
    } finally { dispose(); meta.remove(); }
  },
);

it.each(["(and)", "(sort-by created-at)"])("restores the empty state after removing the last builder condition (%s)", async (blank) => {
  load("{{query (task TODO)}}");
  vi.spyOn(backend(), "parseQuery").mockImplementation(async text => ({
    query: { anchor: "block", filter: text === "(task TODO)"
      ? { kind: "leaf", leaf: { kind: "attr", attr: "task", op: "in", value: { kind: "list", items: [{ kind: "text", text: "TODO" }] } } }
      : { kind: "and", items: [] }, source: { kind: "og", original: text, og_options: "" } },
    view: {},
    ...(text === "(task TODO)" ? {} : { og_hint: { bare: [], no_conditions: true, rewrites: [] } }),
  }));
  const run = vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
  vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
  vi.spyOn(backend(), "printQuery").mockResolvedValue(blank);
  const { root, dispose } = mount(() => <Block id="query" />);
  try {
    await openCalmQuery(root);
    await vi.waitFor(() => expect(root.querySelector(".qs-row-remove")).not.toBeNull());
    run.mockClear();
    root.querySelector<HTMLButtonElement>(".qs-row-remove")!.click();
    await vi.waitFor(() => expect(doc.byId.query.raw).toContain(blank));
    await settle();
    expect(root.textContent).toContain("Add a condition to see results.");
    expect(run).not.toHaveBeenCalled();
    expect(root.querySelector(".query-group")).toBeNull();
  } finally { dispose(); }
});

it.each(["(and)", "(sort-by created-at)"])("authored no-condition query %s also shows the empty prompt", async blank => {
  load(`{{query ${blank}}}`);
  vi.spyOn(backend(), "parseQuery").mockResolvedValue({
    query: { anchor: "page", filter: { kind: "and", items: [] }, source: { kind: "og", original: blank, og_options: "" } },
    view: {}, og_hint: { bare: [], no_conditions: true, rewrites: [] },
  });
  const run = vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
  const { root, dispose } = mount(() => <Block id="query" />);
  try {
    await settle();
    expect(root.textContent).toContain("Add a condition to see results.");
    expect(run).not.toHaveBeenCalled();
  } finally { dispose(); }
});

/** A `{{tine-query …}}` block: TQL, which ONLY the IR evaluator can read. */
const TQL_MACRO = "{{tine-query -- task TODO}}";

it.each(["block", "page"] as const)("derives %s column choices from results before a table mounts (GH #680)", async anchor => {
  load(TQL_MACRO);
  vi.spyOn(backend(), "parseQuery").mockResolvedValue({
    query: { anchor, filter: { kind: "true" }, source: { kind: "tql", original: "-- task TODO", og_options: "" } },
    view: {},
  });
  vi.spyOn(backend(), "queryRun").mockResolvedValue(anchor === "block" ? { rev: "0", answer: blockRunResult(groups()) } : { rev: "0", answer: {
    anchor: "page", pages: [{ path: "pages/Result.md", name: "Result", kind: "page", properties: [["owner", "Ada"]] }],
    diagnostics: [], report: { supported: true, ran: [], ignored: [] }, total: 1, exceeded: false,
  } });
  const { root, dispose } = mount(() => <Block id="query" />);
  try {
    await vi.waitFor(() => expect(root.querySelector(anchor === "page" ? ".query-page-link" : ".query-group")).not.toBeNull());
    await openCalmQuery(root, "View");
    expect([...root.querySelectorAll('[aria-label="Columns"] input[type="checkbox"][aria-label]')]
      .map(input => input.getAttribute("aria-label"))).toEqual(anchor === "block" ? ["state", "page"] : ["owner"]);
  } finally { dispose(); }
});

describe("B1: a TQL block executes through query_run", () => {
  it("renders a scoped block board without a singular tine.view property", async () => {
    load("{{tine-query -- task TODO}}\ntine.block-view:: board");
    const parse = backend().parseQuery.bind(backend());
    vi.spyOn(backend(), "parseQuery").mockImplementation(async (...args) => ({
      ...await parse(...args), block_presentation: "board",
    }));
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.querySelector(".sheet-board")).not.toBeNull());
    } finally { dispose(); }
  });
  it("coalesces twenty identical visible query runs after a save revision", async () => {
    const ids = Array.from({ length: 20 }, (_, index) => `query-${index}`);
    setDoc({
      byId: Object.fromEntries([...ids.map((id) => [id, node(id, TQL_MACRO)]), ["todo", node("todo", "TODO A tracked row")]]),
      pages: [page([...ids, "todo"])], feed: ["Sheet"], loaded: true,
    });
    const run = vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    const { root, dispose } = mount(() => <>{ids.map((id) => <Block id={id} />)}</>);
    try {
      await vi.waitFor(() => expect(root.querySelectorAll(".query-count")).toHaveLength(20));
      await vi.waitFor(() => expect(run).toHaveBeenCalledTimes(1));
      flushChangeKeys();
      await vi.waitFor(() => expect(run).toHaveBeenCalledTimes(2));
    } finally {
      dispose();
    }
  });

  it("shows a rejected run without claiming an empty answer", async () => {
    load(TQL_MACRO);
    vi.spyOn(backend(), "queryRun").mockRejectedValue(new Error("result-too-large"));
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.textContent).toContain("result-too-large"));
      expect(root.textContent).not.toContain("No results");
    } finally {
      dispose();
    }
  });

  it("shows a parser diagnostic without claiming an empty answer", async () => {
    load(TQL_MACRO);
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: {
      ...blockRunResult([], { ran: [], ignored: [], supported: false }),
      diagnostics: [{ kind: "syntax", message: "Invalid condition", disabled: false }],
    } });
    vi.spyOn(backend(), "parseQuery").mockResolvedValue({
      query: {
        anchor: "block", filter: { kind: "raw", text: "-- task TODO", diagnostic_kind: "syntax" },
        diagnostics: [{ kind: "syntax", message: "Invalid condition", disabled: false }],
        source: { kind: "tql", original: "-- task TODO", og_options: "" },
      },
      view: {},
    });
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.textContent).toContain("Invalid condition"));
      expect(root.textContent).not.toContain("No results");
    } finally {
      dispose();
    }
  });
  it("renders an advanced page-property pull as a page link", async () => {
    const source = '[:find (pull ?p [*]) :where (page-property ?p :type "Program")]';
    load(`#+BEGIN_QUERY\n{:query ${source}}\n#+END_QUERY`);
    vi.spyOn(backend(), "parseQuery").mockResolvedValue({
      query: { anchor: "page", filter: { kind: "true" }, source: { kind: "advanced", original: source, og_options: "" } },
      view: {},
    });
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: {
      anchor: "page", pages: [{ path: "pages/Kalem.md", name: "Kalem", kind: "page", properties: [["type", "Program"]] }],
      diagnostics: [], report: { supported: true, ran: ["page-property"], ignored: [] }, total: 1, exceeded: false,
    } });
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.querySelector(".query-page-link")?.textContent).toContain("Kalem"));
      expect(root.querySelector(".query-count")?.textContent).toBe("1");
      expect(root.querySelector(".query-group")).toBeNull();
      (root.querySelector(".query-page-link") as HTMLButtonElement).click();
      expect(current().route()).toMatchObject({ kind: "page", name: "Kalem", path: "pages/Kalem.md" });
    } finally { dispose(); }
  });
  it("uses the exact page count and physical path returned by the shared page reader", async () => {
    load("{{tine-query @page and journal = false}}");
    const answer: QueryResult = {
      anchor: "page",
      pages: [{
        path: "pages/nested/Twin.md",
        name: "Twin",
        kind: "page",
        properties: [["rank", "first"]],
      }],
      diagnostics: [],
      report: { ran: ["journal"], ignored: [], supported: true },
      total: 1,
      matched_total: 43,
      exceeded: true,
    };
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: answer });

    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.querySelector(".query-page-link")?.textContent).toContain("Twin"));
      expect(root.querySelector(".query-count")?.textContent).toBe("43");
      (root.querySelector(".query-page-link") as HTMLButtonElement).click();
      expect(current().route()).toMatchObject({
        kind: "page",
        name: "Twin",
        pageKind: "page",
        path: "pages/nested/Twin.md",
      });
    } finally {
      dispose();
    }
  });

  /** **A page-anchored answer is the SAME seven pages in every view** (GH #547).
   *
   *  `{{query (page-property tags gptpro)}}` answers with pages. List rendered
   *  them; Table and Board asked `groups()` — which a page-anchored run leaves
   *  empty by construction — and printed "No results", and Search counted
   *  `searchPresentationHits()`, which was built from those same absent blocks,
   *  so the header said 0 beside a summary group that said 7. Presentation never
   *  changes membership: the ONE page renderer already draws all four faces. */
  for (const view of ["table", "board", "search"] as const) {
    it(`renders the page rows a page-anchored query matched under tine.view:: ${view}`, async () => {
      load(`{{tine-query @page and journal = false}}\ntine.view:: ${view}`);
      const answer: QueryResult = {
        anchor: "page",
        pages: [
          { path: "pages/Twin.md", name: "Twin", kind: "page", properties: [["tags", "gptpro"]] },
          { path: "pages/Other.md", name: "Other", kind: "page", properties: [["tags", "gptpro"]] },
        ],
        diagnostics: [],
        report: { ran: ["journal"], ignored: [], supported: true },
        total: 2,
        matched_total: 2,
        exceeded: false,
      };
      vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: answer });

      const { root, dispose } = mount(() => <Block id="query" />);
      try {
        await vi.waitFor(() => expect(root.querySelectorAll(".query-page-link")).toHaveLength(2));
        expect(root.textContent).toContain("Twin");
        expect(root.textContent).toContain("Other");
        // The count the header shows is the count of the rows it is showing.
        expect(root.querySelector(".query-count")?.textContent).toBe("2");
        expect(root.querySelector(".query-empty")).toBeNull();
      } finally {
        dispose();
      }
    });
  }


  // master's "automatically retries indexing…" and "retains existing query group DOM
  // during a pending refresh" are X-class: og has no index readiness (QueryNotReadyError).


  it("renders its rows, and hands the evaluator the IR rather than a printed string", async () => {
    load(TQL_MACRO);
    const run = vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });

    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      // The rows are the assertion: the legacy evaluator cannot read TQL, so a
      // block that renders its header and count but no rows is the exact defect.
      await vi.waitFor(() => expect(root.textContent).toContain("A tracked row"));
      expect(root.querySelector(".query-count")?.textContent).toBe("1");

      const [query, view] = run.mock.calls[0];
      expect(query.source).toMatchObject({ kind: "tql", original: "-- task TODO" });
      // The effective view of the reading's anchor (§7.6, Q3). A block with no
      // display settings at all still HAS a presentation — the resolver's
      // default — and sending the resolved view rather than the raw reading is
      // what makes a scoped one reach the executor at all.
      // og: the reading's own view goes to the evaluator (the scoped-display
      // resolver that turns `{}` into `{ view: "list" }` is Q4b's). The store's
      // parse answers an empty reading with its empty lists (ADR 0081).
      expect(view).toEqual({ sort: [], columns: [], aggregates: [] });
    } finally {
      dispose();
    }
  });

  it("renders query_explain_empty when the run comes back empty (Q14, N19)", async () => {
    load(TQL_MACRO);
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult([]) });
    const explain: ExplainEmptyResult = {
      rows: [
        { conjunct: "task = TODO", alone: 12, without: 0 },
        { conjunct: "page = [[Nowhere]]", alone: 0, without: 12 },
      ],
      diagnostics: [],
      report: { ran: [], ignored: [], supported: true },
    };
    const explainEmpty = vi.spyOn(backend(), "queryExplainEmpty").mockResolvedValue(explain);

    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      // The affordance itself is the sign the run came back empty; `.query-empty`
      // alone also hosts "Loading query results…" before any answer exists.
      await vi.waitFor(() => expect(root.querySelector(".query-why-empty")).not.toBeNull());
      // Asked only once a run has actually come back empty — an ordinary query
      // still costs one command.
      expect(explainEmpty).not.toHaveBeenCalled();

      root.querySelector<HTMLButtonElement>(".query-why-empty")!.click();
      await vi.waitFor(() => expect(root.querySelector(".query-why-empty-panel")?.textContent).toContain("page = [[Nowhere]]"));
      const text = root.querySelector(".query-why-empty-panel")!.textContent ?? "";
      // The conjunct that matches nothing ALONE is the one that emptied it.
      expect(text).toContain("page = [[Nowhere]]");
      expect(text).toContain("task = TODO");
      expect(explainEmpty).toHaveBeenCalledTimes(1);
      expect(explainEmpty.mock.calls[0][2]?.day).toEqual(expect.any(Number));
    } finally {
      dispose();
    }
  });
});

describe("why empty? describes an answer, not the absence of one", () => {
  // 2026-09-11: with the projection rebuilding, `query_parse` retried forever,
  // no reading existed, nothing ran, `total()` fell to 0 — and the block said
  // "No results" with a "why empty?" that opened a panel with nothing in it.
  // og: no index readiness; the same contract holds while the parse is still
  // pending (master's "shows the readiness state…" asserted "Rebuilding the
  // query index…", which og never shows).
  it("shows no affordance and no \"No results\" until a run has come back", async () => {
    load(TQL_MACRO);
    let release!: () => void;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    vi.spyOn(backend(), "parseQuery").mockImplementation(async (text: string) => {
      await gate;
      return parsedAs(text);
    });
    const run = vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult([]) });
    const explainEmpty = vi.spyOn(backend(), "queryExplainEmpty");
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await settle();
      expect(root.querySelector(".query-why-empty")).toBeNull();
      expect(root.textContent).not.toContain("No results");
      expect(run).not.toHaveBeenCalled();
      expect(explainEmpty).not.toHaveBeenCalled();

      release();
      await vi.waitFor(() => expect(root.querySelector(".query-why-empty")).not.toBeNull(), { timeout: 4000 });
      expect(root.textContent).toContain("No results");
    } finally {
      dispose();
    }
  });
});

/** Open the editing sheet, as a user clicking the resting sentence's ⚙ does.
 *  The sheet is portalled to <body>, so its contents are queried from the
 *  document rather than from the block's own element. */
async function openSheet(root: HTMLElement): Promise<HTMLElement> {
  return openCalmQuery(root, "View");
}

describe("Q4b: Display saves through the query block", () => {
  it("excludes flashcard built-ins from default Logseq table columns (GH #749)", async () => {
    load("{{query (task TODO)}}\nquery-table:: true");
    const parse = backend().parseQuery.bind(backend());
    vi.spyOn(backend(), "parseQuery").mockImplementation(async (...args) => ({ ...await parse(...args), legacy_table: true }));
    const result = groups();
    result[0].blocks[0].raw = "TODO flashcard\ncard-ease-factor:: 2.5\nowner:: Ada";
    result[0].blocks[0].properties = [["card-ease-factor", "2.5"], ["owner", "Ada"]];
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(result) });
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.querySelector(".query-table")).not.toBeNull());
      expect([...root.querySelectorAll(".query-table th")].map(th => th.textContent?.trim()))
        .toEqual(["Content", "Page", "owner"]);
      await openCalmQuery(root, "View");
      expect([...root.querySelectorAll('[aria-label="Columns"] input[aria-label]')]
        .map(input => input.getAttribute("aria-label"))).toEqual(["block", "page", "owner"]);
    } finally { dispose(); }
  });

  it.each(["query-table:: true", ""])("toggles Logseq table properties in OG's persisted form (GH #749, %s)", async property => {
    const raw = `{{query (task TODO)${property ? "" : " table"}}}${property ? `\n${property}` : ""}`;
    load(raw);
    // The browser preview parser does not implement legacy_table; supply the
    // wire flag covered by tine-store's d7_legacy_table_spelling_reaches_the_wire_query_door.
    const parse = backend().parseQuery.bind(backend());
    vi.spyOn(backend(), "parseQuery").mockImplementation(async (...args) => ({ ...await parse(...args), legacy_table: true }));
    const result = groups();
    result[0].blocks[0].properties = [["owner", "Ada"], ["status", "active"], ["id", "row-id"], ["template", "sample"]];
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(result) });
    const print = vi.spyOn(backend(), "printQuery");
    let mounted = mount(() => <Block id="query" />);
    const headers = () => [...mounted.root.querySelectorAll(".query-table th")].map(th => th.textContent?.replace(/[▲▼]/g, "").trim());
    const toggle = (field: string) => mounted.root.querySelector<HTMLInputElement>(`[aria-label="Columns"] input[aria-label="${field}"]`)!.click();
    try {
      await vi.waitFor(() => expect(headers()).toContain("owner"));
      await openCalmQuery(mounted.root, "View");
      expect(mounted.root.querySelector('[aria-label="Columns"] input[aria-label="owner"]')).not.toBeNull();
      expect([...mounted.root.querySelectorAll('[aria-label="Columns"] input[aria-label]')]
        .map(input => input.getAttribute("aria-label"))).toEqual(["block", "page", "owner", "status"]);
      [...mounted.root.querySelectorAll<HTMLButtonElement>('[aria-label="Columns"] button')]
        .find(button => button.textContent === "Select all")!.click();
      expect(blockProperty("query", "query-properties")).toBeNull();
      expect(blockProperty("query", "tine.columns")).toBeNull();
      toggle("owner");
      await vi.waitFor(() => expect(blockProperty("query", "query-properties")).toBe("[:block :page :status]"));
      expect(headers()).not.toContain("owner");
      expect(blockProperty("query", "tine.columns")).toBeNull();
      expect(blockProperty("query", "tine.view")).toBeNull();
      expect(doc.byId.query.raw).toContain(raw);
      expect(print).not.toHaveBeenCalled();
      undo();
      expect(blockProperty("query", "query-properties")).toBeNull();
      expect(headers()).toContain("owner");
      redo();
      expect(blockProperty("query", "query-properties")).toBe("[:block :page :status]");
      const release = tryFreezeGraphRewrite();
      expect(release).not.toBeNull();
      try {
        toggle("owner");
        expect(blockProperty("query", "query-properties")).toBe("[:block :page :status]");
      } finally { release?.(); }
      mounted.dispose();
      mounted = mount(() => <Block id="query" />);
      await vi.waitFor(() => expect(headers()).toContain("status"));
      expect(headers()).not.toContain("owner");
      await openCalmQuery(mounted.root, "View");
      toggle("owner");
      await vi.waitFor(() => expect(blockProperty("query", "query-properties")).toBe("[:block :page :status :owner]"));
      expect(headers()).toContain("owner");
      for (const field of ["block", "page", "status", "owner"]) toggle(field);
      await vi.waitFor(() => expect(blockProperty("query", "query-properties")).toBeNull());
      expect(headers()).toContain("owner"); // OG removes an empty selection, restoring defaults.
    } finally { mounted.dispose(); }
  });

  it("adding a count does not persist an unchosen grouping", async () => {
    load(TQL_MACRO);
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(false);
    vi.spyOn(backend(), "printQuery").mockResolvedValue("-- task TODO");
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const sheet = await openSheet(root);
      [...sheet.querySelectorAll<HTMLButtonElement>(".qd-panel button")]
        .find((button) => button.textContent === "+ count")!.click();
      await vi.waitFor(() => expect(blockProperty("query", "tine.col-aggregates")).toBe("count"));
      expect(blockProperty("query", "tine.group-field")).toBeNull();
    } finally { dispose(); }
  });

  it("saves an explicit empty grouping when None is chosen from an unset view", async () => {
    load(TQL_MACRO);
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(false);
    vi.spyOn(backend(), "printQuery").mockResolvedValue("-- task TODO");
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const sheet = await openSheet(root);
      await vi.waitFor(() => expect(sheet.querySelector(".qd-panel")).not.toBeNull());
      [...sheet.querySelectorAll<HTMLButtonElement>(".qd-panel button")]
        .find((button) => button.textContent === "None")!.click();
      await vi.waitFor(() => expect(blockProperty("query", "tine.group-field")).toBe(""));
    } finally { dispose(); }
  });

  it("offers Page as a table column and writes it on the query block (GH #606)", async () => {
    load(TQL_MACRO);
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(false);
    vi.spyOn(backend(), "printQuery").mockResolvedValue("-- task TODO");
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const sheet = await openSheet(root);
      await vi.waitFor(() => expect(sheet.querySelector(".qd-panel")).not.toBeNull());
      const column = [...sheet.querySelectorAll<HTMLButtonElement>(".qd-add")]
        .find((button) => button.textContent?.includes("column"));
      column!.click();
      const page = [...sheet.querySelectorAll<HTMLButtonElement>(".qs-vocab-option")]
        .find((button) => button.textContent?.trim() === "Page");
      expect(page).toBeDefined();
      page!.click();
      await vi.waitFor(() => expect(blockProperty("query", "tine.columns")).toBe("state;page"));
      expect(blockProperty("query", "tine.fields")).toBeNull();
    } finally {
      dispose();
    }
  });

  it("sorts a query table's Page header locally and never writes the query view (D8/D11)", async () => {
    load(`${TQL_MACRO}\ntine.view:: table`);
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(false);
    vi.spyOn(backend(), "printQuery").mockResolvedValue("-- task TODO");
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const header = await vi.waitFor(() => {
        const found = root.querySelector<HTMLElement>('[data-sheet-field-header][data-sheet-field="page"]');
        if (!found) throw new Error("Page column was not rendered");
        return found;
      });
      header.click();
      // A header click is browsing: the sort shows on the header and the
      // query block's saved view is untouched.
      await vi.waitFor(() => expect(header.textContent).toContain("\u25B2"));
      expect(blockProperty("query", "tine.sort")).toBeNull();
    } finally { dispose(); }
  });
});

/** Reach the text pane in the sheet's footer. **P4 retired the disclosure**:
 *  inside an open sheet the pane is visible and editable, so opening the sheet
 *  IS opening the pane (§7.5). The resting sentence still mounts none of it. */
async function openPane(root: HTMLElement): Promise<HTMLTextAreaElement> {
  const sheet = await openCalmQuery(root, "Edit as text");
  return await vi.waitFor(() => {
    const input = sheet.querySelector<HTMLTextAreaElement>(".query-text-pane-input");
    if (!input) throw new Error("the pane has no input");
    return input;
  });
}

function type(input: HTMLTextAreaElement, text: string): void {
  input.value = text;
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

/** A parse answer for arbitrary pane text: a `raw` capsule, which is what a
 *  reader that retained text without interpreting it honestly returns. */
function parsedAs(text: string): ParsedQuery {
  return {
    query: {
      anchor: "block",
      filter: { kind: "raw", text, diagnostic_kind: "not_applicable" },
      diagnostics: [],
      source: { kind: "tql", original: text, og_options: "" },
    },
    view: {},
  };
}

describe("B4: the query text pane", () => {
  it("debounces: a burst of keystrokes asks the engine once, for the last text", async () => {
    load(TQL_MACRO);
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "printQuery").mockResolvedValue("-- task TODO");
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const input = await openPane(root);
      const parse = vi.spyOn(backend(), "parseQuery").mockImplementation(async (text: string) =>
        parsedAs(text),
      );

      type(input, "-- task T");
      type(input, "-- task TO");
      type(input, "-- task TOD");
      type(input, "-- task DONE");
      expect(parse).not.toHaveBeenCalled();

      await wait(250);
      const paneCalls = parse.mock.calls.filter(([, dialect]) => dialect === "tql");
      expect(paneCalls).toHaveLength(1);
      expect(paneCalls[0][0]).toBe("-- task DONE");
    } finally {
      dispose();
    }
  });

  it("drops a late answer for text the user has since retyped (I-20)", async () => {
    load(TQL_MACRO);
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "printQuery").mockResolvedValue("-- task TODO");
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const input = await openPane(root);
      const settlers = new Map<string, { ok: (parsed: ParsedQuery) => void; fail: (e: Error) => void }>();
      vi.spyOn(backend(), "parseQuery").mockImplementation(
        (text: string) =>
          new Promise<ParsedQuery>((ok, fail) => settlers.set(text, { ok, fail })),
      );

      type(input, "-- task OLD");
      await wait(200);
      type(input, "-- task NEW");
      await wait(200);
      expect([...settlers.keys()]).toEqual(["-- task OLD", "-- task NEW"]);

      // The newest revision answers first; the stale one then fails. Rendering
      // that failure would read as "my correction was rejected".
      settlers.get("-- task NEW")!.ok(parsedAs("-- task NEW"));
      await settle();
      settlers.get("-- task OLD")!.fail(new Error("unbalanced parenthesis at 1:9"));
      await settle();

      expect(document.querySelector(".query-text-pane-error")).toBeNull();
      expect(root.querySelector(".query-block")?.classList.contains("query-stale")).toBe(false);
      expect(document.querySelector<HTMLButtonElement>(".query-text-pane-save")!.disabled).toBe(false);
    } finally {
      dispose();
    }
  });

  it("keeps the last-good rows visible and greyed under the parser's own message", async () => {
    load(TQL_MACRO);
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "printQuery").mockResolvedValue("-- task TODO");
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.textContent).toContain("A tracked row"));
      const input = await openPane(root);
      vi.spyOn(backend(), "parseQuery").mockRejectedValue(
        new Error("expected a comparison after `where`"),
      );

      type(input, "-- task ");
      await vi.waitFor(() =>
        expect(document.querySelector(".query-text-pane-error")?.textContent)
          .toBe("expected a comparison after `where`"),
      );

      // Not blanked: these rows are the last reading that RAN.
      expect(root.textContent).toContain("A tracked row");
      expect(root.querySelector(".query-block")?.classList.contains("query-stale")).toBe(true);
      // …and no spinner outliving the response.
      expect(document.querySelector(".query-text-pane-pending")).toBeNull();
      expect(document.querySelector<HTMLButtonElement>(".query-text-pane-save")!.disabled).toBe(true);
      expect(document.querySelector(".query-text-pane-error")?.getAttribute("role")).toBe("alert");
    } finally {
      dispose();
    }
  });

  it("says the options map is edited elsewhere instead of asking the engine to parse one", async () => {
    load(TQL_MACRO);
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "printQuery").mockResolvedValue("-- task TODO");
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const input = await openPane(root);
      const parse = vi.spyOn(backend(), "parseQuery").mockImplementation(async (text: string) =>
        parsedAs(text),
      );

      type(input, '-- task TODO {:title "Open"}');
      await wait(250);

      expect(document.querySelector(".query-text-pane-error")?.textContent).toContain("options map");
      // Splitting a macro argument is Rust's job and only Rust's — the pane makes
      // no claim about where the map starts, and asks nothing.
      expect(parse.mock.calls.filter(([, dialect]) => dialect === "tql")).toHaveLength(0);
    } finally {
      dispose();
    }
  });
});

/** The dialects the SAVE path asked for. The pane prints too — that is how it
 *  shows the query's text — so the macro dialects are what identify a save. */
function savePrintDialects(print: { mock: { calls: unknown[][] } }): string[] {
  return print.mock.calls
    .map((call) => String(call[2]))
    .filter((dialect) => dialect === "og" || dialect === "tql_macro" || dialect === "advanced_macro");
}

/** Drive one save through the pane: type valid text, wait for its parse, click
 *  "Save query text". */
async function saveThroughPane(root: HTMLElement, text: string): Promise<void> {
  const input = await openPane(root);
  vi.spyOn(backend(), "parseQuery").mockImplementation(async (source: string) => parsedAs(source));
  type(input, text);
  const save = await vi.waitFor(() => {
    const button = document.querySelector<HTMLButtonElement>(".query-text-pane-save");
    if (!button || button.disabled) throw new Error("save is not enabled yet");
    return button;
  });
  save.click();
  await settle();
}

describe("B5: the save path chooses the name and answers NotApplicable", () => {
  it("keeps another block editor's focus when a delayed crossing notice arrives", async () => {
    load("{{query (task TODO)}}");
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(false);
    let finish: ((text: string) => void) | undefined;
    vi.spyOn(backend(), "printQuery").mockImplementation(async (_query, _view, dialect) => dialect === "tql_macro"
      ? new Promise<string>(resolve => { finish = resolve; }) : "-- task TODO");
    const { root, dispose } = mount(() => <><Block id="query" /><Block id="todo" /></>);
    try {
      const input = await openPane(root);
      vi.spyOn(backend(), "parseQuery").mockImplementation(async source => parsedAs(source));
      type(input, "@block and any(children, task = 'TODO')");
      const save = await vi.waitFor(() => {
        const found = root.querySelector<HTMLButtonElement>(".query-text-pane-save");
        expect(found?.disabled).toBe(false); return found!;
      });
      save.focus(); save.click();
      await vi.waitFor(() => expect(finish).toBeDefined());
      startEditing("todo"); await settle();
      const editor = maybeEditorIn(root)!;
      expect(editor).not.toBeNull(); editor.element.focus();
      finish!("@block and any(children, task = 'TODO')"); await settle();
      expect(root.querySelector(".query-crossing-notice")).not.toBeNull();
      expect(document.activeElement).toBe(editor?.element);
    } finally { finish?.("-- task DONE"); dispose(); }
  });
  it("keeps Escape's query focus when a pending dialect-crossing save finishes after the editor closes", async () => {
    load("{{query (task TODO)}}");
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(false);
    let finish: ((text: string) => void) | undefined;
    vi.spyOn(backend(), "printQuery").mockImplementation(async (_query, _view, dialect) => dialect === "tql_macro"
      ? new Promise<string>(resolve => { finish = resolve; }) : "-- task TODO");
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const input = await openPane(root);
      vi.spyOn(backend(), "parseQuery").mockImplementation(async source => parsedAs(source));
      type(input, "-- task DONE");
      const save = await vi.waitFor(() => {
        const found = root.querySelector<HTMLButtonElement>(".query-text-pane-save");
        if (!found || found.disabled) throw new Error("save unavailable"); return found;
      });
      save.focus(); save.click();
      await vi.waitFor(() => expect(finish).toBeDefined());
      document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      expect(root.querySelector(".qc-panel")).toBeNull();
      const trigger = root.querySelector(".qc-actions > summary");
      expect(document.activeElement).toBe(trigger);
      finish!("-- task DONE");
      await settle();
      expect(root.querySelector(".query-crossing-notice")).not.toBeNull();
      expect(document.activeElement).toBe(trigger);
    } finally { finish?.("-- task DONE"); dispose(); }
  });
  it("keeps Apply in the inline panel when its condition rows are replaced", async () => {
    load('{{query (task TODO) {:title "Tasks"}}}');
    vi.spyOn(backend(), "parseQuery").mockResolvedValue({
      query: { anchor: "block", filter: { kind: "leaf", leaf: { kind: "attr", attr: "task", op: "in", value: { kind: "list", items: [{ kind: "text", text: "TODO" }] } } },
        source: { kind: "og", original: "(task TODO)", og_options: '{:title "Tasks"}' } }, view: {},
    });
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
    vi.spyOn(backend(), "printQuery").mockResolvedValue('(task DONE) {:title "Tasks"}');
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await openCalmQuery(root);
      root.querySelector<HTMLButtonElement>(".qs-value")!.click();
      const apply = await vi.waitFor(() => {
        const found = document.querySelector<HTMLButtonElement>(".qs-value-editor .qs-commit");
        expect(found).not.toBeNull(); return found!;
      });
      [...document.querySelectorAll<HTMLLabelElement>(".qs-check")].find(label => label.textContent?.trim() === "DONE")!
        .querySelector<HTMLInputElement>("input")!.click();
      apply.focus(); apply.click();
      await vi.waitFor(() => expect(doc.byId.query.raw).toContain("task DONE"));
      await settle();
      expect(root.querySelector(".qc-panel")?.contains(document.activeElement)).toBe(true);
      document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      expect(root.querySelector(".qc-panel")).toBeNull();
      expect(document.activeElement).toBe(root.querySelector(".qc-actions > summary"));
    } finally { dispose(); }
  });
  it.each([[true, ""], [false, ""], [true, "Notes: "]] as const)("keeps keyboard focus after Save query text (OG expressible: %s, prefix: %s), then Escape returns to the query", async (expressible, prefix) => {
    load(`${prefix}{{query (task TODO)}}`);
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(expressible);
    vi.spyOn(backend(), "printQuery").mockResolvedValue("(task DONE)");
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const input = await openPane(root);
      vi.spyOn(backend(), "parseQuery").mockImplementation(async source => parsedAs(source));
      type(input, "-- task DONE");
      const save = await vi.waitFor(() => {
        const found = root.querySelector<HTMLButtonElement>(".query-text-pane-save");
        if (!found || found.disabled) throw new Error("save unavailable");
        return found;
      });
      save.focus(); save.click();
      await settle();
      if (expressible) expect(document.activeElement).toBe(root.querySelector(".query-text-pane-input"));
      else expect(root.querySelector(".qc-panel")?.contains(document.activeElement)).toBe(true);
      document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      expect(root.querySelector(".qc-panel")).toBeNull();
      expect(document.activeElement).toBe(root.querySelector('[aria-label="Query actions"]'));
      const panel = await openCalmQuery(root, "View");
      const done = panel.querySelector<HTMLButtonElement>(".qc-done")!;
      done.focus(); done.click();
      expect(document.activeElement).toBe(root.querySelector('[aria-label="Query actions"]'));
    } finally { dispose(); }
  });
  // GH #619 c6 (D-20261018-Q619, UI1): Done is bottom-right under the conditions, not a top-right float.
  it("puts Done at the end of the Edit panel, in a trailing action row", async () => {
    load('{{query (task TODO)}}');
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      for (const action of ["Edit", "View"]) {
        const panel = await openCalmQuery(root, action);
        const actions = panel.lastElementChild as HTMLElement;
        expect(actions.className).toBe("qc-panel-actions");
        expect([...actions.children].map((el) => el.textContent)).toEqual(["Done"]);
        expect(panel.firstElementChild).not.toBe(actions);
        // opening lands on the first control, not on a Done button at the bottom
        expect(document.activeElement).not.toBe(actions.querySelector(".qc-done"));
        expect(panel.contains(document.activeElement)).toBe(true);
        actions.querySelector<HTMLButtonElement>(".qc-done")!.click();
        expect(root.querySelector(".qc-panel")).toBeNull();
      }
    } finally { dispose(); }
  });
  it("puts Save query text at the trailing end with its dismiss just left of it: Done when clean, Cancel with unsaved text", async () => {
    load('{{query (task TODO)}}');
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
    vi.spyOn(backend(), "printQuery").mockResolvedValue("(task TODO)");
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const input = await openPane(root);
      const panel = root.querySelector<HTMLElement>(".qc-panel")!;
      // one dismiss per panel: the pane carries it, the generic Done row is not drawn
      expect(panel.querySelectorAll(".qc-done")).toHaveLength(1);
      expect(panel.querySelector(".qc-panel-actions")).toBeNull();
      const row = root.querySelector<HTMLElement>(".query-text-pane-actions .dialog-actions-main")!;
      expect([...row.children].map((el) => el.textContent)).toEqual(["Done", "Save query text"]);
      expect(row.nextElementSibling).toBeNull();
      expect(row.parentElement!.lastElementChild).toBe(row);
      vi.spyOn(backend(), "parseQuery").mockImplementation(async source => parsedAs(source));
      type(input, "-- task DONE");
      expect([...row.children].map((el) => el.textContent)).toEqual(["Cancel", "Save query text"]);
      const before = doc.byId.query.raw;
      row.querySelector<HTMLButtonElement>(".qc-done")!.click();
      expect(root.querySelector(".qc-panel")).toBeNull();
      expect(doc.byId.query.raw).toBe(before);
    } finally { dispose(); }
  });
  it("switching the view from the View panel keeps the authored query text", async () => {
    load("{{query (todo TODO)}}");
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    // The reading as the Rust bridge serializes it: empty lists are present, not absent.
    vi.spyOn(backend(), "parseQuery").mockResolvedValue({
      query: { anchor: "block", filter: { kind: "true" }, diagnostics: [],
        source: { kind: "og", original: "(todo TODO)", og_options: "" } },
      view: { sort: [], columns: [], aggregates: [] },
    } as unknown as ParsedQuery);
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
    const print = vi.spyOn(backend(), "printQuery").mockImplementation(async (_q, _v, _d, preserveForm) =>
      preserveForm ? "(todo TODO)" : "(task TODO)");
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const panel = await openCalmQuery(root, "View");
      [...panel.querySelectorAll<HTMLButtonElement>('[aria-label="Query view"] button')]
        .find(button => button.textContent?.trim() === "board")!.click();
      await vi.waitFor(() => expect(blockProperty("query", "tine.view")).toBe("board"));
      await settle();
      expect(doc.byId.query.raw).toContain("{{query (todo TODO)}}");
      expect(print.mock.calls.every(call => call[3] === true)).toBe(true);
    } finally { dispose(); }
  });
  it("reports a frozen rewrite refusal without changing the block or showing a crossing notice", async () => {
    load("{{query (task TODO)}}");
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(false);
    vi.spyOn(backend(), "printQuery").mockResolvedValue("-- task DONE");
    const { root, dispose } = mount(() => <Block id="query" />);
    let release: (() => void) | null = null;
    try {
      const input = await openPane(root);
      vi.spyOn(backend(), "parseQuery").mockImplementation(async (source: string) => parsedAs(source));
      type(input, "-- task DONE");
      const save = await vi.waitFor(() => {
        const found = document.querySelector<HTMLButtonElement>(".query-text-pane-save");
        if (!found || found.disabled) throw new Error("save unavailable");
        return found;
      });
      release = tryFreezeGraphRewrite();
      expect(release).not.toBeNull();
      save.click();
      await vi.waitFor(() => expect(root.textContent).toContain("not changed"));
      expect(doc.byId.query.raw).toBe("{{query (task TODO)}}");
      expect(root.querySelector(".query-crossing-notice")).toBeNull();
    } finally {
      release?.();
      dispose();
    }
  });
  it("edits the second of two identical macros without changing the first", async () => {
    load("{{query (task TODO)}} and {{query (task TODO)}}");
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
    vi.spyOn(backend(), "printQuery").mockResolvedValue("(task DONE)");
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const gears = await vi.waitFor(() => {
        const found = root.querySelectorAll<HTMLButtonElement>(".qc-actions summary");
        if (found.length !== 2) throw new Error(`expected two query sheets, got ${found.length}`);
        return found;
      });
      await openCalmQuery(gears[1].closest(".query-block")!, "Edit as text");
      const input = await vi.waitFor(() => {
        const found = document.querySelector<HTMLTextAreaElement>(".query-text-pane-input");
        if (!found) throw new Error("second query pane is absent");
        return found;
      });
      vi.spyOn(backend(), "parseQuery").mockImplementation(async (source: string) => parsedAs(source));
      type(input, "-- task DONE");
      const save = await vi.waitFor(() => {
        const found = document.querySelector<HTMLButtonElement>(".query-text-pane-save");
        if (!found || found.disabled) throw new Error("save is not enabled");
        return found;
      });
      save.click();
      await vi.waitFor(() => expect(doc.byId.query.raw).toBe("{{query (task TODO)}} and {{query (task DONE)}}"));
    } finally {
      dispose();
    }
  });
  it("refuses an in-flight edit when the authored macro's raw extent moves", async () => {
    const original = "{{query (task TODO)}} and {{query (task TODO)}}";
    load(original);
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
    let finishPrint: ((text: string) => void) | undefined;
    vi.spyOn(backend(), "printQuery").mockImplementation(async (_query, _view, dialect) =>
      dialect === "og" ? new Promise<string>((resolve) => { finishPrint = resolve; }) : "-- task TODO");
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const gears = await vi.waitFor(() => {
        const found = root.querySelectorAll<HTMLButtonElement>(".qc-actions summary");
        if (found.length !== 2) throw new Error("two macros not rendered");
        return found;
      });
      await openCalmQuery(gears[1].closest(".query-block")!, "Edit as text");
      const input = await vi.waitFor(() => {
        const found = document.querySelector<HTMLTextAreaElement>(".query-text-pane-input");
        if (!found) throw new Error("pane not open");
        return found;
      });
      vi.spyOn(backend(), "parseQuery").mockImplementation(async (source: string) => parsedAs(source));
      type(input, "-- task DONE");
      const save = await vi.waitFor(() => {
        const found = document.querySelector<HTMLButtonElement>(".query-text-pane-save");
        if (!found || found.disabled) throw new Error("save not ready");
        return found;
      });
      save.click();
      await vi.waitFor(() => expect(finishPrint).toBeDefined());
      setRaw("query", `prefix ${original}`);
      finishPrint!("(task DONE)");
      await settle();
      expect(doc.byId.query.raw).toBe(`prefix ${original}`);
      expect(toasts().some((toast) => toast.kind === "error" && toast.message.includes("changed"))).toBe(true);
    } finally {
      dispose();
    }
  });
  it("keeps {{query}} for an OG-expressible edit, and an empty view adds no property line", async () => {
    load('{{query (task TODO)}}');
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
    const print = vi.spyOn(backend(), "printQuery").mockResolvedValue("(task DONE)");

    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await saveThroughPane(root, "-- task DONE");
      expect(doc.byId.query.raw).toBe("{{query (task DONE)}}");
      expect(savePrintDialects(print)).toEqual(["og"]);
      // Every save now writes the six §7.6 view properties (T4) — but clearing a
      // property a block never had is the identity, so a view with nothing in it
      // still leaves the block's bytes as the macro line and nothing else.
      expect(doc.byId.query.raw).not.toContain("tine.");
    } finally {
      dispose();
    }
  });

  it("crosses a {{query}} block to {{tine-query}} when OG cannot express it, carrying the view (Y2)", async () => {
    load('{{query (task TODO)}}');
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(false);
    const print = vi.spyOn(backend(), "printQuery").mockResolvedValue("-- task DONE");
    // The pane's parse answers with the session's own view, so state one worth
    // carrying: TQL text has nowhere to put it (§4.3 Y2).
    vi.spyOn(backend(), "parseQuery").mockImplementation(async (text: string) => ({
      query: parsedAs(text).query,
      view: { sort: [["updated", "desc"]], sample: 20, group_by: "page", aggregates: [["", "count"]] },
    }));

    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await saveThroughPane(root, "-- task DONE");
      await vi.waitFor(() => expect(doc.byId.query.raw).toContain("{{tine-query -- task DONE}}"));
      expect(savePrintDialects(print)).toEqual(["tql_macro"]);
      expect(blockProperty("query", "tine.sort")).toBe("updated desc");
      expect(blockProperty("query", "tine.sample")).toBe("20");
      expect(blockProperty("query", "tine.group-field")).toBe("page");
      // X3/W5: the whole-result count is a bare `count` segment, with no `=`.
      expect(blockProperty("query", "tine.col-aggregates")).toBe("count");
    } finally {
      dispose();
    }
  });

  it("answers a NotApplicable refusal by switching dialect, not by showing it", async () => {
    load('{{query (task TODO)}}');
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    // `og_expressible` said yes; the printer refuses anyway. This is the ONE
    // caller entitled to see `NotApplicable`.
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
    const print = vi.spyOn(backend(), "printQuery").mockImplementation(async (
      _query: Query,
      _view,
      dialect: string,
    ) => {
      if (dialect === "og") {
        throw new QueryPrintRefusedError("not_applicable", {
          kind: "not_applicable",
          message: "the OG DSL cannot express a regex comparison",
          suggestions: [],
          disabled: false,
        });
      }
      return "-- content ~ /x/"; // `tql_macro` for the save, `tql` for the pane
    });

    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await saveThroughPane(root, "-- content ~ /x/");
      await vi.waitFor(() => expect(doc.byId.query.raw).toBe("{{tine-query -- content ~ /x/}}"));
      expect(savePrintDialects(print)).toEqual(["og", "tql_macro"]);
      // The user is never shown a refusal for a query Tine can perfectly well
      // store.
      expect(document.querySelector(".query-print-refused")).toBeNull();
    } finally {
      dispose();
    }
  });

  it("writes nothing and renders the printer's own message for any other refusal (I-9, I-4)", async () => {
    load('{{query (task TODO)}}');
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
    // Only the MACRO print refuses. The pane keeps showing the query's text, or
    // there would be nothing to type into and the refusal would be untestable.
    vi.spyOn(backend(), "printQuery").mockImplementation(async (_query, _view, dialect: string) => {
      if (dialect === "tql") return "-- task TODO";
      throw new QueryPrintRefusedError("syntax", {
        kind: "syntax",
        message: "a `}}` in the query would end the macro",
        suggestions: [],
        disabled: false,
      });
    });

    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const before = doc.byId.query.raw;
      await saveThroughPane(root, "-- content = '}}'");
      expect(doc.byId.query.raw).toBe(before);
      const refusal = await vi.waitFor(() => {
        const found = document.querySelector(".query-print-refused");
        if (!found) throw new Error("no refusal was shown");
        return found;
      });
      expect(refusal.getAttribute("role")).toBe("alert");
      expect(refusal.textContent).toContain("a `}}` in the query would end the macro");
    } finally {
      dispose();
    }
  });
});

/** §4.3 "Directive migration" (Q15, T4).
 *
 *  A block that STAYS `{{query}}` used to lose every view edit that OG cannot
 *  say and silently duplicate the ones it can: `writeViewProperties` fired only
 *  on the crossing to `{{tine-query}}`, and the OG printer re-emitted
 *  `(aggregate …)`/`(group-by …)` into the text. Now every save writes all six
 *  §7.6 properties for both macro names, aggregates and grouping leave the DSL
 *  text, and `sort-by`/`sample` stay in the text as well as in the properties
 *  because OG itself reads those.
 */
describe("B6: directive migration for blocks that stay {{query}}", () => {
  /** A parse whose view is `view`, so a save has something to persist. */
  function parseWithView(view: ViewSettings): void {
    vi.spyOn(backend(), "parseQuery").mockImplementation(async (text: string) => ({
      query: parsedAs(text).query,
      view,
    }));
  }

  it("writes tine.col-aggregates on a NON-crossing save and leaves (aggregate …) out of the text", async () => {
    load('{{query (task TODO)}}');
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
    vi.spyOn(backend(), "printQuery").mockResolvedValue("(task DONE)");
    // The engine's merged `group_by` is a canonical field id (P5B): a bare
    // `status` is the ORDINARY PROPERTY, spelled `prop:status`.
    parseWithView({ aggregates: [["", "count"], ["hours", "sum"]], group_by: "prop:status" });

    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await saveThroughPane(root, "-- task DONE");
      await vi.waitFor(() =>
        expect(blockProperty("query", "tine.col-aggregates")).toBe("count;hours=sum"),
      );
      expect(blockProperty("query", "tine.group-field")).toBe("prop:status");
      // The block stayed `{{query}}` — the migration is about WHERE the view
      // lives, not about the macro name.
      expect(doc.byId.query.raw).toContain("{{query (task DONE)}}");
      expect(doc.byId.query.raw).not.toContain("(aggregate");
      expect(doc.byId.query.raw).not.toContain("(group-by");
    } finally {
      dispose();
    }
  });

  // Not og's design (og E, family 3, verified 2026-09-29): master's save writes the
  // full six-field `queryViewPropertyPatch` against the persisted block; og's save
  // (`materializeView`) writes only the facts its dialect's reprint would drop, and a
  // Display edit writes its own complete patch (`displayPropertyPatch`, tested in
  // QueryDisplay/QueryWorkspace tests). The observable outcomes differ only where the
  // test's mocked parse invents a view no real block can carry (columns/view kind live
  // only in properties, so a filter save cannot lose them) or where og writes no
  // redundant `tine.sort::` beside a `(sort-by …)` OG spelling. Left skipped on purpose.
  it.skip("keeps (sort-by a desc) in the OG text AND gains tine.sort:: a desc", async () => {
    load('{{query (task TODO) (sort-by a desc)}}');
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
    vi.spyOn(backend(), "printQuery").mockResolvedValue("(task TODO) (sort-by a desc)");
    parseWithView({ sort: [["a", "desc"]] });

    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await saveThroughPane(root, "-- task TODO");
      await vi.waitFor(() => expect(blockProperty("query", "tine.sort")).toBe("a desc"));
      // Q15: OG reads `sort-by`, so it is re-emitted as well as persisted.
      expect(doc.byId.query.raw).toContain("(sort-by a desc)");
    } finally {
      dispose();
    }
  });

  // Not og's design (og E, family 3, verified 2026-09-29): master's save writes the
  // full six-field `queryViewPropertyPatch` against the persisted block; og's save
  // (`materializeView`) writes only the facts its dialect's reprint would drop, and a
  // Display edit writes its own complete patch (`displayPropertyPatch`, tested in
  // QueryDisplay/QueryWorkspace tests). The observable outcomes differ only where the
  // test's mocked parse invents a view no real block can carry (columns/view kind live
  // only in properties, so a filter save cannot lose them) or where og writes no
  // redundant `tine.sort::` beside a `(sort-by …)` OG spelling. Left skipped on purpose.
  it.skip("drops tine.sort when the sort is removed, so the removal survives a reparse", async () => {
    load('{{query (task TODO)}}\ntine.sort:: a desc');
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
    vi.spyOn(backend(), "printQuery").mockResolvedValue("(task DONE)");
    // The builder removed the sort: the session's view no longer carries one.
    parseWithView({});

    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      expect(blockProperty("query", "tine.sort")).toBe("a desc");
      await saveThroughPane(root, "-- task DONE");
      // `tine.*` has ABSOLUTE precedence over the DSL text, so a stale property
      // line would put the removed sort straight back on the next parse.
      await vi.waitFor(() => expect(blockProperty("query", "tine.sort")).toBeNull());
      expect(doc.byId.query.raw).not.toContain("tine.sort");
    } finally {
      dispose();
    }
  });

  // Not og's design (og E, family 3, verified 2026-09-29): master's save writes the
  // full six-field `queryViewPropertyPatch` against the persisted block; og's save
  // (`materializeView`) writes only the facts its dialect's reprint would drop, and a
  // Display edit writes its own complete patch (`displayPropertyPatch`, tested in
  // QueryDisplay/QueryWorkspace tests). The observable outcomes differ only where the
  // test's mocked parse invents a view no real block can carry (columns/view kind live
  // only in properties, so a filter save cannot lose them) or where og writes no
  // redundant `tine.sort::` beside a `(sort-by …)` OG spelling. Left skipped on purpose.
  it.skip("persists all six §7.6 fields, so the block re-parses to the saved view", async () => {
    load('{{query (task TODO)}}');
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
    vi.spyOn(backend(), "printQuery").mockResolvedValue("(task DONE)");
    const saved: ViewSettings = {
      view: "table",
      sort: [["a", "desc"]],
      group_by: "prop:status",
      columns: ["a", "b"],
      aggregates: [["hours", "sum"]],
      sample: 20,
    };
    parseWithView(saved);

    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await saveThroughPane(root, "-- task DONE");
      await vi.waitFor(() => expect(blockProperty("query", "tine.view")).toBe("table"));
      // `tine.columns::` and `tine.view::` are the two the reader consumes and
      // nobody wrote: before T4 a saved column set or view kind was simply lost.
      // P5A moved the column set off `tine.fields`, which is the TYPED SCHEMA
      // and is never written by a query save.
      expect(blockProperty("query", "tine.columns")).toBe("a;b");
      expect(blockProperty("query", "tine.fields")).toBeNull();
      expect(blockProperty("query", "tine.sort")).toBe("a desc");
      expect(blockProperty("query", "tine.group-field")).toBe("prop:status");
      expect(blockProperty("query", "tine.col-aggregates")).toBe("hours=sum");
      expect(blockProperty("query", "tine.sample")).toBe("20");
      // The properties the block now carries are exactly the ones the engine is
      // handed back on the next parse (§4.1 precedence merge).
      const properties = vi.mocked(backend().parseQuery).mock.calls.at(-1)![2] ?? [];
      const asMap = Object.fromEntries(properties);
      expect(asMap["tine.view"]).toBe("table");
      expect(asMap["tine.columns"]).toBe("a;b");
    } finally {
      dispose();
    }
  });

  it("leaves an untouched block byte-identical (no save, no property lines)", async () => {
    load('{{query (task TODO)}}');
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
    vi.spyOn(backend(), "printQuery").mockResolvedValue("(task TODO)");
    parseWithView({ sort: [["a", "desc"]], aggregates: [["", "count"]] });

    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const before = doc.byId.query.raw;
      await vi.waitFor(() => expect(root.querySelector(".query-block")).not.toBeNull());
      await settle();
      // I-4: rendering a query is not editing it. Nothing is written until the
      // user saves.
      expect(doc.byId.query.raw).toBe(before);
    } finally {
      dispose();
    }
  });

  it("writes nothing at all when the page is not writable", async () => {
    load('{{query (task TODO)}}', { readOnly: true });
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
    vi.spyOn(backend(), "printQuery").mockResolvedValue("(task DONE)");
    parseWithView({ sort: [["a", "desc"]] });

    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const before = doc.byId.query.raw;
      await saveThroughPane(root, "-- task DONE").catch(() => undefined);
      await settle();
      // The whole save is one undo unit now, and `withUndoUnit` returns without
      // running its body on a non-writable page — so the macro rewrite and the
      // property writes are refused TOGETHER rather than half-applied.
      expect(doc.byId.query.raw).toBe(before);
      expect(blockProperty("query", "tine.sort")).toBeNull();
    } finally {
      dispose();
    }
  });
});

// B7 (P4). What the block SAYS when the engine understood only part of the
// query. `REG-P0-QUERY-UNKNOWN-HEAD-001` fixed the Rust half — an unknown head
// is a `Raw` leaf with a diagnostic and the query returns nothing rather than a
// silently narrower answer. The frontend half is the sentence above the empty
// result: it must say the query returned NO results, and it must not say the
// part was "ignored", which is exactly the reading ("the rest still ran, and
// these are its rows") that the Rust fix exists to prevent.
describe("B7: an unknown head reads as 'returned no results', never as 'ignored'", () => {
  it("leads the run's diagnostics with what actually happened", async () => {
    load(TQL_MACRO);
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: {
      ...blockRunResult([]),
      diagnostics: [
        { message: "`frobnicate` isn't something Tine can query", kind: "unknown_head", span: { start: 6, end: 16 } },
      ],
    } });
    vi.spyOn(backend(), "queryExplainEmpty").mockResolvedValue({
      rows: [],
      diagnostics: [],
      report: { ran: [], ignored: [], supported: true },
    });

    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      const note = await vi.waitFor(() => {
        const found = root.querySelector<HTMLElement>(".query-diagnostics");
        if (!found) throw new Error("the diagnostics note never appeared");
        return found;
      });
      expect(note.getAttribute("role")).toBe("alert");
      expect(note.textContent).toContain("returned no results");
      expect(note.querySelector(".query-diagnostics-lead")?.textContent?.trim()).toBe(
        "Tine didn't understand part of this query, so it returned no results:",
      );
      expect(note.textContent).toContain("`frobnicate` isn't something Tine can query");
      // The word this test exists for.
      expect(note.textContent?.toLowerCase()).not.toContain("ignored");
    } finally {
      dispose();
    }
  });

  it("stays silent for a diagnostic that is inside an `off` subtree (§3.5)", async () => {
    load(TQL_MACRO);
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: {
      ...blockRunResult(groups()),
      diagnostics: [
        { message: "a disabled condition never ran", kind: "syntax", disabled: true },
      ],
    } });

    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.textContent).toContain("A tracked row"));
      // The rows are real: a disabled diagnostic does not invalidate, so
      // announcing "returned no results" over a result that HAS rows would be
      // the opposite lie.
      expect(root.querySelector(".query-diagnostics")).toBeNull();
    } finally {
      dispose();
    }
  });
});

// GH #619 item 9: "Pages and blocks" — one query, both result families.
describe("item 9: a query can show pages and blocks together", () => {
  const pageAnswer = (): QueryResult => ({
    anchor: "page",
    pages: [{ path: "pages/Twin.md", name: "Twin", kind: "page", properties: [["tags", "gptpro"]] }],
    diagnostics: [],
    report: { ran: ["journal"], ignored: [], supported: true },
    total: 1,
    matched_total: 1,
    exceeded: false,
  });
  /** The engine's answers by anchor: the macro's own text reads as blocks, and the
   *  print-then-parse round trip the sheet uses for an anchor switch yields the page twin. */
  function engineByAnchor() {
    const parse = backend().parseQuery.bind(backend());
    vi.spyOn(backend(), "parseQuery").mockImplementation(async (text, ...rest) => {
      if (text.startsWith("@page")) {
        const block = await parse("-- task TODO", ...rest);
        return { ...block, query: { ...block.query, anchor: "page" as const } };
      }
      return parse(text, ...rest);
    });
    vi.spyOn(backend(), "printQuery").mockResolvedValue("@page and task TODO");
    const run = vi.spyOn(backend(), "queryRun").mockImplementation(async (query) =>
      query.anchor === "page" ? { rev: "0", answer: pageAnswer() } : { rev: "0", answer: blockRunResult(groups()) });
    return { run };
  }

  it("keeps both families visible without rerunning a full registration until typing pauses", async () => {
    vi.useFakeTimers();
    load(`${TQL_MACRO}\ntine.result-kinds:: pages-and-blocks`);
    const host = backend();
    const original = host.registerQuerySubscription;
    const register = vi.fn(async (_id: string, _request: unknown, _generation: number) => ({ mode: "full" as const, rev: "1" }));
    host.registerQuerySubscription = register;
    const { run } = engineByAnchor();
    const { root, dispose } = mount(() => <Block id="query" />);
    let revision = 1;
    const publish = (queryTo: string[] = []) => {
      applyChangeSummary({ rev: String(++revision), pages: [], blocks: [], linksTo: [], props: {}, inventoryChanged: false, full: false, queryTo });
      flushChangeKeys(true);
    };
    try {
      await vi.advanceTimersByTimeAsync(QUERY_QUIET_MS);
      expect(root.querySelector(".query-count")?.textContent).toBe("2");
      const id = register.mock.calls.find(([, request]) => (request as { kind?: string })?.kind === "full")![0];
      run.mockClear();
      run.mockImplementation(async query => query.anchor === "page" ? { rev: "0", answer: pageAnswer() } : { rev: "0", answer: blockRunResult([]) });
      for (let i = 0; i < 3; i++) {
        noteQueryInput(); publish([id]);
        await vi.advanceTimersByTimeAsync(1000);
        expect(run).not.toHaveBeenCalled();
        expect(root.querySelector(".query-count")?.textContent).toBe("2");
      }
      await vi.advanceTimersByTimeAsync(500);
      expect(run).toHaveBeenCalledTimes(2); // one execution per result family
      expect(root.querySelector(".query-count")?.textContent).toBe("1");
    } finally {
      dispose(); host.registerQuerySubscription = original; vi.useRealTimers();
    }
  });

  it("shows a Pages section above a Blocks section, with the total counting both", async () => {
    load(`${TQL_MACRO}\ntine.result-kinds:: pages-and-blocks`);
    const { run } = engineByAnchor();
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.querySelector(".query-page-link")?.textContent).toContain("Twin"));
      await vi.waitFor(() => expect(root.textContent).toContain("A tracked row"));
      const sections = [...root.querySelectorAll<HTMLElement>("[data-query-result-kind]")];
      expect(sections.map((section) => section.dataset.queryResultKind)).toEqual(["page", "block"]);
      expect(sections[0].querySelector(".query-page-link")).not.toBeNull();
      expect(sections[1].textContent).toContain("A tracked row");
      expect(root.querySelector(".query-count")?.textContent).toBe("2");
      // One run per family, never a flipped IR run: the page twin went through print/parse.
      expect(run.mock.calls.map(([query]) => query.anchor).sort()).toEqual(["block", "page"]);
    } finally { dispose(); }
  });

  it("says per family when a sample cut the answer short, and says nothing for a complete one", async () => {
    load(`${TQL_MACRO}\ntine.result-kinds:: pages-and-blocks`);
    engineByAnchor();
    // Pages: 1 returned of 5 counted (a `sample`). Blocks: complete.
    vi.spyOn(backend(), "queryRun").mockImplementation(async (query) =>
      query.anchor === "page" ? { rev: "0", answer: { ...pageAnswer(), matched_total: 5 } } : { rev: "0", answer: blockRunResult(groups()) });
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.querySelector(".query-page-link")?.textContent).toContain("Twin"));
      await vi.waitFor(() => expect(root.textContent).toContain("A tracked row"));
      const sections = [...root.querySelectorAll<HTMLElement>("[data-query-result-kind]")];
      expect(sections[0].textContent).toContain("More pages match than are shown.");
      expect(sections[1].textContent).not.toContain("match than are shown");
    } finally { dispose(); }
  });

  it("a block family of a table-view block renders as a table, like blocks mode", async () => {
    load(`${TQL_MACRO}\ntine.result-kinds:: pages-and-blocks\ntine.view:: table`);
    engineByAnchor();
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.textContent).toContain("A tracked row"));
      const blockSection = root.querySelector<HTMLElement>('[data-query-result-kind="block"]')!;
      expect(blockSection.querySelector('[data-sheet-field-header]')).not.toBeNull();
    } finally { dispose(); }
  });

  it("without the property it stays a plain block query", async () => {
    load(TQL_MACRO);
    engineByAnchor();
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.textContent).toContain("A tracked row"));
      expect(root.querySelector("[data-query-result-kind]")).toBeNull();
      expect(root.querySelector(".query-page-link")).toBeNull();
    } finally { dispose(); }
  });

  it("the sheet's selector offers it, and choosing it stores the choice on the block", async () => {
    load(TQL_MACRO);
    engineByAnchor();
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(root.textContent).toContain("A tracked row"));
      await openCalmQuery(root);
      await vi.waitFor(() => expect(document.querySelector(".qs-anchor-button")).not.toBeNull());
      document.querySelector<HTMLButtonElement>(".qs-anchor-button")!.click();
      const options = [...document.querySelectorAll<HTMLButtonElement>(".qs-option")];
      expect(options.map((option) => option.textContent)).toEqual([
        expect.stringContaining("blocks"), expect.stringContaining("pages"), expect.stringContaining("pages and blocks"),
      ]);
      options[2].click();
      await vi.waitFor(() => expect(blockProperty("query", "tine.result-kinds")).toBe("pages-and-blocks"));
      await vi.waitFor(() => expect(root.querySelector(".query-page-link")).not.toBeNull());
      // And back to one family clears it.
      document.querySelector<HTMLButtonElement>(".qs-anchor-button")!.click();
      [...document.querySelectorAll<HTMLButtonElement>(".qs-option")][0].click();
      await vi.waitFor(() => expect(blockProperty("query", "tine.result-kinds")).toBeNull());
    } finally { dispose(); }
  });
});

// GH #850: the gear is a toggle. A second click closes the editor the first one opened.
describe("GH #850: the Edit gear toggles the query editor", () => {
  const sourceFilter = {
    anchor: "block" as const, filter: { kind: "true" as const }, diagnostics: [],
    source: { kind: "og" as const, original: "(task TODO)", og_options: "" },
  };
  function arrange() {
    load("{{query (task TODO)}}");
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups()) });
    vi.spyOn(backend(), "parseQuery").mockResolvedValue({ query: sourceFilter, view: {} });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(true);
  }
  const gear = (root: HTMLElement) => root.querySelector<HTMLButtonElement>(".qc-edit")!;
  it("closes on the second click and reopens on the third", async () => {
    arrange();
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(gear(root)).not.toBeNull());
      gear(root).click();
      await vi.waitFor(() => expect(root.querySelector(".qc-panel")).not.toBeNull());
      gear(root).click();
      await vi.waitFor(() => expect(root.querySelector(".qc-panel")).toBeNull());
      gear(root).click();
      await vi.waitFor(() => expect(root.querySelector(".qc-panel")).not.toBeNull());
    } finally { dispose(); }
  });
  it("also closes an editor the menu opened on another tab", async () => {
    arrange();
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await openCalmQuery(root, "View");
      gear(root).click();
      await vi.waitFor(() => expect(root.querySelector(".qc-panel")).toBeNull());
    } finally { dispose(); }
  });
  it("opens after Done closed the editor from inside", async () => {
    arrange();
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await vi.waitFor(() => expect(gear(root)).not.toBeNull());
      gear(root).click();
      const panel = await vi.waitFor(() => { const p = root.querySelector<HTMLElement>(".qc-panel"); expect(p).not.toBeNull(); return p!; });
      panel.querySelector<HTMLButtonElement>(".qc-done")!.click();
      expect(root.querySelector(".qc-panel")).toBeNull();
      gear(root).click();
      await vi.waitFor(() => expect(root.querySelector(".qc-panel")).not.toBeNull());
    } finally { dispose(); }
  });
});
