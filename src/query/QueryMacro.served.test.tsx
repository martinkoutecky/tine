import { readNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { batch } from "solid-js";
import { render } from "solid-js/web";
import { backend, type Backend } from "../interface/backend";
import { invalidateBinding } from "../binding";
import { answerCurrent, flushChangeKeys, releaseOutsideChange, tick } from "../changeKeys";
import { applyChangeSummary, setChangeSummaryBaseline } from "../changeSummary";
import { answerRead, resetStore } from "../document";
import { setDoc } from "../document/model";
import { graphIdentity, graphReads } from "../backends/graphForwards";
import { bumpGraphEpoch, graphMeta, setGraphMeta } from "../graphSession";
import { journalClock, setCurrentDayKeyForTest } from "../journal";
import { openMockGraph } from "../backends/mockGraph";
import { graphOwner } from "../owned";
import { bothFamilies } from "./queryTwin";
import { initParser } from "../text/parse";
import { blockRunResult } from "../tests/queryReadingsTestkit";
import type { Served } from "../types";
import { QueryMacro } from "./QueryMacro";
import type { QueryResult } from "./queryIr";

const firstDay = 20301010;
const nextDay = 20301011;
const resources: (() => void)[] = [];

beforeAll(initParser);
afterEach(() => {
  resources.splice(0).forEach(close => close());
  vi.restoreAllMocks();
  resetStore();
});

function pane(body: string, raw?: string) {
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <QueryMacro body={body} hostRaw={raw ? { raw, format: "md" } : undefined} />, root);
  resources.push(() => { dispose(); root.remove(); });
  return root;
}

function graph(revision = "1") {
  bumpGraphEpoch();
  setDoc({ byId: {}, pages: [], feed: [], loaded: true });
  setChangeSummaryBaseline(revision);
}

function register(revision: () => string) {
  const host = backend();
  const original = host.registerQuerySubscription;
  const registration = vi.fn<NonNullable<typeof original>>(async (_id, request) => {
    if (request?.kind === "query") expect(request.context?.day).toEqual(expect.any(Number));
    return { mode: "narrow", rev: revision() };
  });
  host.registerQuerySubscription = registration;
  resources.unshift(() => { host.registerQuerySubscription = original; });
  return registration;
}

function block(text: string) {
  return blockRunResult([{ page: "Plans", kind: "page", blocks: [
    { id: text, raw: text, collapsed: false, children: [] },
  ], ...readNow() }]);
}

it.each([false, true])("same-revision replies use the window day during clock lag (both families: %s)", async both => {
  graph();
  const originalDay = journalClock.shown();
  setCurrentDayKeyForTest(firstDay);
  register(() => "1");
  vi.spyOn(backend(), "printQuery").mockResolvedValue("@page and day = today");
  let clockDay = firstDay;
  let holdRollover = false;
  let firstOwn: Served<QueryResult> | undefined;
  let markPending!: () => void;
  const duringRollover = new Promise<void>(resolve => { markPending = resolve; });
  resources.push(markPending, () => setCurrentDayKeyForTest(originalDay));
  const run = vi.spyOn(backend(), "queryRun").mockImplementation(async (query, _view, context) => {
    expect(context?.day).toEqual(expect.any(Number));
    const day = context?.day ?? clockDay;
    if (holdRollover && day === nextDay) await duringRollover;
    const answer: QueryResult = query.anchor === "page" ? {
      anchor: "page", pages: [{ name: `page as of ${day}`, path: `pages/plan-${day}.md`, kind: "page", properties: [] }],
      diagnostics: [], report: { ran: [], ignored: [], supported: true }, total: 1, matched_total: 1, exceeded: false, as_of_day: day,
    } : { ...block(`block as of ${day}`), as_of_day: day };
    const served = { rev: "1", answer };
    if (query.anchor === "block") firstOwn ??= served;
    return served;
  });
  const mount = () => pane("tine-query @block and page.day = today", both ? "tine.result-kinds:: pages-and-blocks" : undefined);
  const expectDay = (root: HTMLElement, day: number) => {
    expect(root.textContent).toContain(`block as of ${day}`);
    if (both) expect(root.textContent).toContain(`page as of ${day}`);
  };
  const calls = () => run.mock.calls.map(([query, , context]) => [query.anchor, context?.day]);
  const first = mount();
  await vi.waitFor(() => expectDay(first, firstDay));
  const deref = WeakRef.prototype.deref;
  const collected = vi.spyOn(WeakRef.prototype, "deref").mockImplementation(function (this: WeakRef<object>) {
    const value = deref.call(this);
    // The window keeps its own copy of an answer, around the same blocks.
    const blocks = (served: unknown) => { const answer = (served as Served<QueryResult> | undefined)?.answer; return answer?.anchor === "block" ? answer.groups[0]?.blocks : undefined; };
    return blocks(value) && blocks(value) === blocks(firstOwn) ? undefined : value;
  });
  clockDay = nextDay;
  const second = mount();
  try {
    await vi.waitFor(() => expectDay(second, firstDay));
    expect(calls()).toEqual(both ? [["block", firstDay], ["page", firstDay], ["block", firstDay]]
      : [["block", firstDay], ["block", firstDay]]);
  } finally { collected.mockRestore(); }
  holdRollover = true;
  setCurrentDayKeyForTest(nextDay);
  await vi.waitFor(() => expect(calls().at(-1)).toEqual(["block", nextDay]));
  expectDay(first, firstDay);
  expectDay(second, firstDay);
  markPending();
  await vi.waitFor(() => { expectDay(first, nextDay); expectDay(second, nextDay); });
  expect(calls().filter(([, day]) => day === nextDay)).toEqual(both
    ? [["block", nextDay], ["page", nextDay]] : [["block", nextDay]]);
});

it.each([false, true])("late pane shares its newer view and keeps proven unchanged rows (summary arrived: %s)", async delivered => {
  graph();
  let rev = "1";
  const registration = register(() => rev);
  const run = vi.spyOn(backend(), "queryRun").mockImplementation(async () => ({
    rev, answer: {
      anchor: "page", pages: [{ name: "Plans", path: "pages/Plans.md", kind: "page", properties: [] }],
      diagnostics: [], report: { ran: [], ignored: [], supported: true }, total: 1, exceeded: false,
    },
  }));
  const first = pane("query (page-tags [[topic]])");
  const row = (root: HTMLElement) => root.querySelector<HTMLButtonElement>(".query-page-link");
  await vi.waitFor(() => expect(row(first)?.textContent).toContain("Plans"));
  const original = row(first)!;
  original.focus();
  rev = "2";
  if (delivered) {
    applyChangeSummary({ rev, pages: ["unrelated"], blocks: [], linksTo: [],
      props: {}, inventoryChanged: false, full: false, queryTo: [] });
    flushChangeKeys(true);
  }
  const second = pane("query (page-tags [[topic]])");
  await vi.waitFor(() => expect(row(second)?.textContent).toContain("Plans"));
  if (delivered) {
    expect(row(first)).toBe(original);
    expect(document.activeElement).toBe(original);
  } else {
    await vi.waitFor(() => expect(original.isConnected).toBe(false));
    expect(row(first)?.textContent).toContain("Plans");
  }
  expect(run).toHaveBeenCalledTimes(2);
  expect(registration.mock.calls.filter(([, request]) => request?.kind === "query").length).toBeGreaterThanOrEqual(2);
});

it("two panes share one new query read after a relevant release", async () => {
  graph();
  let rev = "1";
  const registration = register(() => rev);
  const run = vi.spyOn(backend(), "queryRun").mockImplementation(async () => ({ rev, answer: block(`Result ${rev}`) }));
  const first = pane("query (task TODO)"), second = pane("query (task TODO)");
  await vi.waitFor(() => {
    expect(first.textContent).toContain("Result 1");
    expect(second.textContent).toContain("Result 1");
  });
  expect(run).toHaveBeenCalledTimes(1);
  rev = "2";
  const queryTo = registration.mock.calls.filter(([, request]) => request?.kind === "query").map(([id]) => id);
  applyChangeSummary({ rev, pages: ["plans"], blocks: [], linksTo: [],
    props: {}, inventoryChanged: false, full: false, queryTo });
  flushChangeKeys(true);
  await vi.waitFor(() => {
    expect(first.textContent).toContain("Result 2");
    expect(second.textContent).toContain("Result 2");
  });
  expect(run).toHaveBeenCalledTimes(2);
});

it("reuses an in-flight reply served by the publication that later releases", async () => {
  graph();
  const registration = register(() => "1");
  let land!: (value: Served<QueryResult>) => void;
  const run = vi.spyOn(backend(), "queryRun").mockImplementation(() => new Promise(resolve => { land = resolve; }));
  const root = pane("query (task TODO)");
  await vi.waitFor(() => expect(run).toHaveBeenCalledTimes(1));
  land({ rev: "2", answer: block("New view") });
  await vi.waitFor(() => expect(root.textContent).toContain("New view"));
  const queryTo = registration.mock.calls.filter(([, request]) => request?.kind === "query").map(([id]) => id);
  applyChangeSummary({ rev: "2", pages: ["plans"], blocks: [], linksTo: [],
    props: {}, inventoryChanged: false, full: false, queryTo });
  flushChangeKeys(true);
  await new Promise(resolve => setTimeout(resolve, 0));
  expect(root.textContent).toContain("New view");
  expect(run).toHaveBeenCalledTimes(1);
});

it("an outside change with a revision and no summary refreshes an older query", async () => {
  graph();
  let rev = "1";
  register(() => rev);
  const run = vi.spyOn(backend(), "queryRun").mockImplementation(async () => ({ rev, answer: block(`Result ${rev}`) }));
  const first = pane("query (task TODO)");
  await vi.waitFor(() => expect(first.textContent).toContain("Result 1"));
  rev = "2";
  releaseOutsideChange(null, rev);
  await vi.waitFor(() => expect(first.textContent).toContain("Result 2"));
  expect(run).toHaveBeenCalledTimes(2);
});

it("mixedTwinTest stamps the combined rows at the older view and rereads the older family", async () => {
  graph();
  let rev = "1";
  register(() => rev);
  vi.spyOn(backend(), "printQuery").mockImplementation(async () => {
    rev = "2";
    return "@page and task TODO";
  });
  const run = vi.spyOn(backend(), "queryRun").mockImplementation(async query => query.anchor === "block"
    ? { rev, answer: block(`Block view ${rev}`) }
    : { rev, answer: { anchor: "page", pages: [{ name: "Page view 2", path: "pages/P.md", kind: "page", properties: [] }],
      diagnostics: [], report: { ran: [], ignored: [], supported: true }, total: 1, exceeded: false } });
  const { query, view } = await backend().parseQuery("task TODO", "tql");
  const mixed = await bothFamilies(graphOwner(), {
    scope: "mixed-proof", key: "twin-proof", floor: 1n, query, view,
    context: { day: journalClock.shown() },
    own: await answerRead(async () => ({ rev: "1", answer: block("Block view 1") })),
  });
  expect(mixed?.both.pages[0]?.name).toBe("Page view 2");
  expect(mixed?.blockGroups[0]?.blocks[0]?.raw).toBe("Block view 1");
  expect(answerCurrent({ rev: BigInt(mixed!.rev), tick: tick() }, 2n)).toBe(false);
  rev = "1";
  run.mockClear();
  const root = pane("tine-query task TODO", "tine.result-kinds:: pages-and-blocks");
  await vi.waitFor(() => {
    expect(root.textContent).toContain("Block view 2");
    expect(root.textContent).toContain("Page view 2");
  });
  expect(run.mock.calls.map(([asked]) => asked.anchor)).toEqual(["block", "page", "block"]);
});

it("keeps inline searches with distinct page-match scopes in distinct entries", async () => {
  graph();
  register(() => "1");
  const search = vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({
    rev: "1", answer: { hits: [], diagnostics: [], explanation: { branches: [] }, has_more: { pages: false, blocks: false }, cancelled: false },
  });
  pane('query (search "needle")', "tine.view:: search\ntine.page-match-scope:: names");
  pane('query (search "needle")', "tine.view:: search\ntine.page-match-scope:: content");
  await vi.waitFor(() => expect(search).toHaveBeenCalledTimes(2));
  expect(search.mock.calls.map(call => call[6]).sort()).toEqual(["content", "names"]);
});

it.each([false, true])("separates twin views while sharing their identical own run (reverse mount: %s)", async reverse => {
  graph();
  register(() => "1");
  const body = "tine-query task TODO";
  const other = "@page and task TODO";
  vi.spyOn(backend(), "printQuery").mockResolvedValue(other);
  vi.spyOn(backend(), "parseQuery").mockImplementation(async (source, _dialect, properties) => {
    const twin = source === other;
    const host = new Map(properties);
    return {
      query: { anchor: twin ? "page" : "block", filter: { kind: "true" }, source: { kind: "tql", original: source } },
      view: twin ? {
        sample: Number(host.get("tine.sample") ?? "4"),
        sort: [["page", host.get("tine.sort")?.endsWith("desc") ? "desc" : "asc"]],
      } : {},
    };
  });
  const run = vi.spyOn(backend(), "queryRun").mockImplementation(async (query, view, context) => {
    expect(context?.day).toBe(journalClock.shown());
    if (query.anchor === "block") return { rev: "1", answer: block("own row") };
    const names = ["Alpha", "Beta", "Gamma", "Omega"];
    if (view.sort?.[0]?.[1] === "desc") names.reverse();
    const pages = names.slice(0, view.sample).map(name => ({ name, path: `pages/${name}.md`, kind: "page" as const, properties: [] }));
    return { rev: "1", answer: { anchor: "page", pages, diagnostics: [], report: { ran: [], ignored: [], supported: true },
      total: pages.length, exceeded: false } };
  });
  const rows = (root: HTMLElement) => Array.from(root.querySelectorAll(".query-page-link"), node => node.textContent);
  const panes = reverse ? [1, 4] : [4, 1];
  for (const sample of panes) {
    const root = pane(body, `tine.result-kinds:: pages-and-blocks\ntine.sample:: ${sample}\ntine.sort:: page ${sample === 1 ? "desc" : "asc"}`);
    await vi.waitFor(() => expect(rows(root)).toEqual(sample === 1 ? ["Omega"] : ["Alpha", "Beta", "Gamma", "Omega"]));
  }
  expect(run.mock.calls.map(([query]) => query.anchor)).toEqual(["block", "page", "page"]);
});

it("a new Store for the same graph can answer below a retired binding's floor", async () => {
  const file = "pages/Task.md";
  const makeGraph = (text: string) => openMockGraph(new Map([
    [file, `- TODO ${text}\n`],
    ["pages/Spare.md", "- extra page\n"],
  ]));
  const old = makeGraph("retired-a");
  await old.current().write("pages/Spare.md", null);
  const other = makeGraph("graph-b");
  const reopened = makeGraph("reopened-a");
  for (const store of [old, other, reopened]) resources.unshift(() => store.current().retire());
  const original = graphMeta();
  resources.unshift(() => setGraphMeta(original));
  let generation = 0;
  const host = backend();
  vi.spyOn(host, "graphBindingGeneration").mockImplementation(() => generation);
  let reading: Pick<Backend, "queryRun" | "pageInventory"> = graphReads(old.read);
  let revision = "0";
  register(() => revision);
  const replies: Served<QueryResult>[] = [];
  vi.spyOn(host, "queryRun").mockImplementation(async (...args) => {
    const result = await reading.queryRun(...args);
    replies.push(result);
    return result;
  });
  async function bind(root: string, store: typeof old) {
    reading = graphReads(store.read);
    const { meta } = await graphIdentity(store.read);
    revision = (await reading.pageInventory()).rev;
    batch(() => {
      generation++;
      invalidateBinding();
      setGraphMeta({ ...meta, root });
      graph(revision);
    });
  }
  await bind("/A", old);
  const page = pane("query (task TODO)");
  await vi.waitFor(() => expect(page.textContent).toContain("retired-a"));
  const oldRevision = replies[0]!.rev;
  releaseOutsideChange(null, oldRevision);
  applyChangeSummary({ rev: String(BigInt(oldRevision) + 1n), full: true, pages: [], blocks: [],
    linksTo: [], props: {}, inventoryChanged: false, queryTo: [] });
  await bind("/B", other);
  await vi.waitFor(() => expect(page.textContent).toContain("graph-b"));
  await bind("/A", reopened);
  await vi.waitFor(() => expect(page.textContent).toContain("reopened-a"));
  expect(page.textContent).not.toContain("retired-a");
  expect(BigInt(replies.at(-1)!.rev)).toBeLessThan(BigInt(oldRevision));
});
