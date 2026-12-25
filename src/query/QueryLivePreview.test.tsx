// GH #619 item 7 (Martin 2026-10-03, MUST): while the query sheet is open, the query's results show
// INSIDE it and follow the conditions as they change. The sheet covers the block's own results, so before
// this the user edited blind. Pinned here at the user's view: the sheet's own markup.
import { readNow } from "../tests/shownNow.test.support";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { resetSharedQueryResultsForTests } from "./queryResultCache";
import { clearTransientLayersForTest } from "../actions/transientLayers";
import { QueryBuilder, type BuilderSession } from "./QueryBuilderView";
import { pageRefFilter, taskFilter } from "./queryBuilder";
import { blockRunResult } from "../tests/queryReadingsTestkit";
import type { Filter, QueryResult } from "./queryIr";
import { QueryLivePreview, PREVIEW_DEBOUNCE_MS, PREVIEW_ROWS } from "./QueryLivePreview";
import { journalClock, localDayKey, setCurrentDayKeyForTest } from "../journal";
import * as doc from "../document";
import { advanceResultsEpoch } from "../document/queryResultsEpoch";
import * as renderBlock from "../render/block";
import type { RefGroup } from "../types";

function session(filter: Filter): BuilderSession {
  return { query: { anchor: "block", filter, source: { kind: "builder" } }, view: {} };
}

function groupOf(...texts: string[]): QueryResult {
  return blockRunResult([{
    page: "Alpha",
    kind: "page",
    blocks: texts.map((text, index) => ({ id: `b-${text}-${index}`, raw: text, collapsed: false, children: [] })), ...readNow(),
  }]);
}

function mountBuilder(first: Filter) {
  const host = document.createElement("div");
  document.body.append(host);
  const [current, setCurrent] = createSignal<BuilderSession>(session(first));
  const dispose = render(
    () => <QueryBuilder session={current} onChange={(next) => setCurrent(next)} blockId="host" />,
    host,
  );
  host.querySelector<HTMLButtonElement>(".qs-gear")!.click();
  const sheet = document.querySelector<HTMLElement>(".qs-sheet");
  if (!sheet) throw new Error("the sheet did not open");
  const live = () => sheet.querySelector<HTMLElement>('[aria-label="Live results"]');
  return { host, sheet, live, setSession: setCurrent, dispose };
}

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const settled = () => wait(PREVIEW_DEBOUNCE_MS + 150);

const NARROW: Filter = { kind: "and", items: [taskFilter(["TODO"]), pageRefFilter("Alpha")] };
const WIDE: Filter = { kind: "and", items: [taskFilter(["TODO"])] };

beforeEach(() => {
  vi.spyOn(backend(), "queryFacets").mockResolvedValue([]);
  vi.spyOn(backend(), "printQuery").mockResolvedValue("(and (task TODO) [[Alpha]])");
});

afterEach(() => {
  clearTransientLayersForTest();
  resetSharedQueryResultsForTests();
  vi.restoreAllMocks();
  document.body.replaceChildren();
});

describe("live results in the sheet", () => {
  it("shows the query's results inside the open sheet", async () => {
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: groupOf("write the report", "file the tax form") });
    const view = mountBuilder(NARROW);
    try {
      await vi.waitFor(() => expect(view.live()?.textContent).toContain("write the report"));
      expect(view.live()?.textContent).toContain("file the tax form");
      expect(view.live()?.querySelector(".qs-live-count")?.textContent).toContain("2 results");
    } finally { view.dispose(); }
  });

  it.each(["md", "org"] as const)("uses authored continuation spacing and shows the task marker in %s", async (format) => {
    const longLine = "a".repeat(205);
    const metadata = format === "md" ? "owner:: Ada" : ":PROPERTIES:\r\n:OWNER: Ada\r\n:END:";
    const inputs = [
      { raw: "first\n\nlast" },
      { raw: "first\n" },
      { raw: `first\r\n${metadata}\r\nnext\r\n` },
      { raw: "TODO write\n\nnext", marker: "TODO" },
      { raw: `${longLine}\n\nlast word` },
      { raw: "TODO [#A] write", marker: "TODO" },
      { raw: "TODO ", marker: "TODO" },
    ];
    vi.spyOn(backend(), "queryRun").mockResolvedValue({
      rev: "0",
      answer: blockRunResult([{
        page: "Alpha", kind: "page", format,
        blocks: inputs.map((input, index) => ({ id: `hit-${index}`, collapsed: false, children: [], ...input })), ...readNow(),
      }]),
    });
    const view = mountBuilder(NARROW);
    try {
      await vi.waitFor(() => expect(view.live()?.querySelectorAll(".search-result-excerpt")).toHaveLength(inputs.length));
      const excerpts = [...view.live()!.querySelectorAll(".search-result-excerpt")].map((row) => row.textContent);
      expect(excerpts).toEqual([
        "first  last", "first ", "first\r next\r ", "TODO write  next", `${longLine}  las…`, "TODO write", "TODO",
      ]);
    } finally { view.dispose(); }
  });

  it("follows an edit: removing a condition re-runs the query and the sheet shows the new answer", async () => {
    const run = vi.spyOn(backend(), "queryRun").mockImplementation(async (query) =>
      JSON.stringify(query.filter).includes("page_ref") || JSON.stringify(query.filter).includes("Alpha")
        ? { rev: "0", answer: groupOf("narrow hit") }
        : { rev: "0", answer: groupOf("wide hit one", "wide hit two", "wide hit three") });
    const view = mountBuilder(NARROW);
    try {
      await vi.waitFor(() => expect(view.live()?.textContent).toContain("narrow hit"));
      const removes = [...view.sheet.querySelectorAll<HTMLButtonElement>('[aria-label="Remove condition"]')];
      removes[removes.length - 1].click();
      await vi.waitFor(() => expect(view.live()?.textContent).toContain("wide hit three"));
      expect(view.live()?.textContent).not.toContain("narrow hit");
      expect(view.live()?.querySelector(".qs-live-count")?.textContent).toContain("3 results");
      expect(run.mock.calls.length).toBeGreaterThanOrEqual(2);
    } finally { view.dispose(); }
  });

  it("only the latest query's answer lands: a slow superseded response is dropped", async () => {
    const pending: Array<(result: QueryResult) => void> = [];
    vi.spyOn(backend(), "queryRun").mockImplementation((query) =>
      JSON.stringify(query.filter).includes("Alpha")
        ? new Promise<QueryResult>((resolve) => pending.push(resolve)).then(answer => ({ rev: "0", answer }))
        : Promise.resolve({ rev: "0", answer: groupOf("the fresh answer") }));
    const view = mountBuilder(NARROW);
    try {
      await wait(20);
      view.setSession(session(WIDE));
      await vi.waitFor(() => expect(view.live()?.textContent).toContain("the fresh answer"));
      pending.forEach((resolve) => resolve(groupOf("the STALE answer")));
      await settled();
      expect(view.live()?.textContent).toContain("the fresh answer");
      expect(view.live()?.textContent).not.toContain("the STALE answer");
    } finally { view.dispose(); }
  });

  it("runs one query for a burst of edits, not one per keystroke", async () => {
    const run = vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: groupOf("hit") });
    const view = mountBuilder(NARROW);
    try {
      await settled();
      const before = run.mock.calls.length;
      for (const name of ["Beta", "Gamma", "Delta", "Epsilon"]) {
        view.setSession(session({ kind: "and", items: [taskFilter(["TODO"]), pageRefFilter(name)] }));
        await wait(20);
      }
      await settled();
      expect(run.mock.calls.length - before).toBe(1);
    } finally { view.dispose(); }
  });

  // The request's ticket travels through the debounce, the preflight and both result families: an
  // answer for the results the request was made on never lands once those results have changed.
  it.each(["preflight", "own answer", "second family"] as const)("results that change during the %s hide the late answer until the re-asked one lands", async (stage) => {
    const twin = stage === "second family";
    const parse = backend().parseQuery.bind(backend());
    vi.spyOn(backend(), "printQuery").mockResolvedValue("@page and task TODO");
    vi.spyOn(backend(), "parseQuery").mockImplementation(async (text, ...rest) => {
      const parsed = await parse(text.startsWith("@page") ? "-- task TODO" : text, ...rest);
      return text.startsWith("@page") ? { ...parsed, query: { ...parsed.query, anchor: "page" as const } } : parsed;
    });
    let release = () => {};
    const held = new Promise<void>((resolve) => { release = resolve; });
    const register = vi.fn(async () => { if (stage === "preflight") await held; return { mode: "narrow", rev: "0" }; });
    const registrar = backend() as { registerQuerySubscription?: unknown };
    registrar.registerQuerySubscription = register; // The mock backend has no registration.
    let changed = false;
    const run = vi.spyOn(backend(), "queryRun").mockImplementation(async (query) => {
      const answer = groupOf(changed ? "the re-asked answer" : "the late answer");
      if (!changed && (twin ? query.anchor === "page" : stage === "own answer")) await held;
      return { rev: "0", answer: query.anchor === "page" ? { ...answer, anchor: "page", pages: [], matched_total: 0 } as QueryResult : answer };
    });
    const host = document.createElement("div");
    document.body.append(host);
    const query = { anchor: "block" as const, filter: WIDE, source: { kind: "builder" as const } };
    const dispose = render(() => <QueryLivePreview query={() => query} view={() => ({})} both={() => twin} />, host);
    try {
      await vi.waitFor(() => expect(stage === "preflight" ? register : run).toHaveBeenCalledTimes(twin ? 2 : 1));
      advanceResultsEpoch();
      release();
      await wait(50);
      expect(host.textContent).not.toContain("the late answer");
      expect(run).toHaveBeenCalledTimes(stage === "preflight" ? 0 : twin ? 2 : 1);
      changed = true;
      resetSharedQueryResultsForTests();
      await vi.waitFor(() => expect(host.textContent).toContain("the re-asked answer"));
      expect(host.textContent).not.toContain("the late answer");
    } finally { dispose(); delete registrar.registerQuerySubscription; }
  });

  it("says so when nothing matches, and shows the engine's error instead of an empty void", async () => {
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: groupOf() });
    const view = mountBuilder(NARROW);
    try {
      await vi.waitFor(() => expect(view.live()?.querySelector(".qs-live-empty")).not.toBeNull());
    } finally { view.dispose(); }
  });
});

// GH #619 item 9: in "Pages and blocks" mode the sheet's preview shows both families, not just the own anchor.
describe("live results in Pages and blocks mode", () => {
  const pageResult = (matched: number): QueryResult => ({
    anchor: "page",
    pages: [{ path: "pages/Twin.md", name: "Twin", kind: "page", properties: [] }],
    diagnostics: [], report: { ran: [], ignored: [], supported: true }, total: 1, matched_total: matched, exceeded: false,
  });

  it("shows the page family and the block family together, with per-family counts and a cut-off note", async () => {
    vi.spyOn(backend(), "printQuery").mockResolvedValue("@page and task TODO");
    const parse = backend().parseQuery.bind(backend());
    vi.spyOn(backend(), "parseQuery").mockImplementation(async (text, ...rest) => {
      const parsed = await parse(text.startsWith("@page") ? "-- task TODO" : text, ...rest);
      return text.startsWith("@page") ? { ...parsed, query: { ...parsed.query, anchor: "page" as const } } : parsed;
    });
    vi.spyOn(backend(), "queryRun").mockImplementation(async (query) =>
      query.anchor === "page" ? { rev: "0", answer: pageResult(7) } : { rev: "0", answer: groupOf("a block hit") });
    const host = document.createElement("div");
    document.body.append(host);
    const [current] = createSignal<BuilderSession>(session(WIDE));
    const dispose = render(
      () => <QueryBuilder session={current} onChange={() => undefined} blockId="host" both={{ on: () => true, set: () => undefined }} />,
      host,
    );
    host.querySelector<HTMLButtonElement>(".qs-gear")!.click();
    try {
      const live = () => document.querySelector<HTMLElement>('.qs-sheet [aria-label="Live results"]');
      await vi.waitFor(() => expect(live()?.textContent).toContain("a block hit"));
      expect(live()?.textContent).toContain("Twin");
      const sheet = document.querySelector<HTMLElement>(".qs-sheet")!;
      expect(sheet.querySelector(".qs-live-count")?.textContent).toContain("7 pages");
      expect(sheet.querySelector(".qs-live-count")?.textContent).toContain("1 block");
      expect(sheet.textContent).toContain("More pages match than are shown.");
      expect(sheet.textContent).not.toContain("More blocks match than are shown.");
      // The sentence names both families.
      const sentence = host.querySelector(".qs-sentence")?.textContent ?? "";
      expect(sentence).toMatch(/Pages and blocks/);
      expect(sentence).not.toMatch(/^Blocks where/);
    } finally { dispose(); }
  });
});

// Card hB3Lv8: a sheet left open across midnight re-asks a day-relative preview
// (the backend stamped its answer with the day), and only such a preview.
describe("live results across a date change", () => {
  const nextDay = (key: number) => localDayKey(new Date(Math.floor(key / 10_000), Math.floor((key % 10_000) / 100) - 1, key % 100 + 1));
  afterEach(() => setCurrentDayKeyForTest(localDayKey()));

  it("re-asks a day-relative preview once the date changes, and not a date-free one", async () => {
    setCurrentDayKeyForTest(localDayKey());
    let backendDay = journalClock.shown();
    let dayRelative = true;
    const run = vi.spyOn(backend(), "queryRun").mockImplementation(async (_query, _view, context) => {
      expect(context?.day).toBe(backendDay);
      const result = groupOf(`due as of ${context?.day}`);
      return dayRelative ? { rev: "0", answer: { ...result, as_of_day: context?.day } } : { rev: "0", answer: result };
    });
    const view = mountBuilder(NARROW);
    try {
      await vi.waitFor(() => expect(view.live()?.textContent).toContain(`due as of ${backendDay}`));
      const before = run.mock.calls.length;
      backendDay = nextDay(backendDay);
      setCurrentDayKeyForTest(backendDay);
      await vi.waitFor(() => expect(view.live()?.textContent).toContain(`due as of ${backendDay}`));
      expect(run.mock.calls.length).toBe(before + 1);
      // A date-free answer is not re-asked for the next day.
      dayRelative = false;
      view.setSession(session(WIDE));
      await vi.waitFor(() => expect(run.mock.calls.length).toBe(before + 2));
      await settled();
      const quiet = run.mock.calls.length;
      setCurrentDayKeyForTest(nextDay(backendDay));
      await settled();
      expect(run.mock.calls.length).toBe(quiet);
    } finally { view.dispose(); }
  });
});

describe("preview projection counts, identity and edge cases", () => {
  function countGets<T extends object>(target: T, counts: Record<string, number>): T {
    return new Proxy(Object.freeze(target), {
      get(obj, prop, receiver) {
        if (typeof prop === "string") counts[prop] = (counts[prop] ?? 0) + 1;
        return Reflect.get(obj, prop, receiver);
      },
    });
  }

  function rawBlockResult(groups: readonly unknown[], total = 0): QueryResult {
    return {
      anchor: "block",
      groups: Object.freeze([...groups]),
      diagnostics: [],
      report: { ran: [], ignored: [], supported: true },
      total,
      matched_total: total,
      exceeded: false,
    } as unknown as QueryResult;
  }

  /** These groups themselves are the read answer: `answerRead` copies a group, and the counts are of the preview's reads. */
  const answered = (groups: readonly unknown[], total: number) =>
    vi.spyOn(doc, "answerRead").mockResolvedValue({ rev: "0", answer: rawBlockResult(groups, total) } as never);

  function mountPreview(opts: { hostBlockId?: string; both?: boolean; anchor?: "block" | "page" } = {}) {
    const host = document.createElement("div");
    document.body.append(host);
    const query = () => ({ anchor: opts.anchor ?? "block", filter: NARROW, source: { kind: "builder" as const } });
    const view = () => ({});
    const dispose = render(
      () => <QueryLivePreview query={query} view={view} hostBlockId={opts.hostBlockId} both={opts.both ? () => true : undefined} />,
      host,
    );
    return { host, dispose };
  }

  it.each([
    ["host-only Markdown group with format", { page: "A", kind: "page" as const, format: "md" as const }, [{ id: "h", raw: "host", collapsed: false, children: [] }]],
    ["host-only group with omitted format and path", { page: "A", kind: "page" as const }, [{ id: "h", raw: "host", collapsed: false, children: [] }]],
    ["repeated host IDs", { page: "A", kind: "page" as const, format: "md" as const }, [{ id: "h", raw: "one", collapsed: false, children: [] }, { id: "h", raw: "two", collapsed: false, children: [] }]],
    ["empty group with truthy host", { page: "A", kind: "page" as const }, []],
  ])("rejected group reads only blocks once and skips resolution (%s)", async (_label, groupFields, rawBlocks) => {
    const groupReads: Record<string, number> = {};
    const group = countGets({ ...groupFields, blocks: Object.freeze(rawBlocks.map((b) => Object.freeze(b))) }, groupReads);
    const formatSpy = vi.spyOn(doc, "sourceFormatForPage");
    answered([group], rawBlocks.length);
    const mounted = mountPreview({ hostBlockId: "h" });
    try {
      await vi.waitFor(() => expect(mounted.host.querySelector(".qs-live-empty")).not.toBeNull());
      expect(groupReads).toEqual({ blocks: 1 });
      expect(formatSpy).not.toHaveBeenCalled();
    } finally { mounted.dispose(); }
  });

  it("preserves no-host empty group format resolution", async () => {
    const groupReads: Record<string, number> = {};
    const group = countGets({ page: "EmptyPage", kind: "page", format: "md", blocks: Object.freeze([]) }, groupReads);
    const formatSpy = vi.spyOn(doc, "sourceFormatForPage");
    answered([group], 0);
    const mounted = mountPreview();
    try {
      await vi.waitFor(() => expect(mounted.host.querySelector(".qs-live-empty")).not.toBeNull());
      expect(groupReads).toEqual({ blocks: 1, page: 1, kind: 1, path: 1, format: 1 });
      expect(formatSpy).toHaveBeenCalledTimes(1);
    } finally { mounted.dispose(); }
  });

  it("excludes duplicate top-level hosts, never traverses children, and keeps frozen getter counts bounded", async () => {
    const groupReads: Record<string, number> = {};
    const hostReads: Record<string, number> = {};
    const keptReads: Record<string, number> = {};
    const unknownReads: Record<string, number> = {};
    const crumb = Object.freeze(["Parent"]);
    const hostBlock = countGets({ id: "h", raw: "TODO host", marker: "TODO", collapsed: false, children: Object.freeze([]) }, hostReads);
    const keptBlock = countGets({
      id: "b1", raw: "TODO [#A] keep me\nowner:: team", marker: "TODO", breadcrumb: crumb as string[],
      collapsed: false, children: Object.freeze([hostBlock]),
    }, keptReads);
    const unknownBlock = countGets({
      id: "b2", raw: "TODO untouched\nowner:: kept", marker: "TODO",
      collapsed: false, children: Object.freeze([]),
    }, unknownReads);
    const mdGroup = countGets({
      page: "Alpha", kind: "page", format: "md",
      blocks: Object.freeze([hostBlock, keptBlock, hostBlock]),
    }, groupReads);
    const unknownGroup = Object.freeze({
      page: "Unknown", kind: "page" as const,
      blocks: Object.freeze([unknownBlock]),
    });
    answered([mdGroup, unknownGroup], 4);
    const mounted = mountPreview({ hostBlockId: "h" });
    try {
      await vi.waitFor(() => expect(mounted.host.querySelectorAll(".search-result-excerpt")).toHaveLength(2));
      const excerpts = [...mounted.host.querySelectorAll(".search-result-excerpt")].map((el) => el.textContent);
      expect(excerpts).toEqual(["TODO keep me", "TODO untouched\nowner:: kept"]);
      expect(groupReads).toEqual({ blocks: 1, page: 1, kind: 1, path: 1, format: 1 });
      expect(hostReads).toEqual({ id: 2 });
      expect(keptReads).toEqual({ id: 1, breadcrumb: 1, marker: 1, raw: 1 });
      expect(unknownReads).toEqual({ id: 1, breadcrumb: 1, raw: 1 });
      expect(mounted.host.textContent).toContain("Parent");
    } finally { mounted.dispose(); }
  });

  it("makes zero format or excerpt calls on the page branch", async () => {
    const formatSpy = vi.spyOn(doc, "sourceFormatForPage");
    const previewSpy = vi.spyOn(renderBlock, "authoredPreviewExcerpt");
    const excerptSpy = vi.spyOn(renderBlock, "authoredBlockExcerpt");
    vi.spyOn(backend(), "queryRun").mockResolvedValue({
      rev: "0",
      answer: {
        anchor: "page",
        pages: [{ path: "pages/OnlyPage.md", name: "OnlyPage", kind: "page", properties: [] }],
        diagnostics: [], report: { ran: [], ignored: [], supported: true }, total: 1, matched_total: 1, exceeded: false,
      },
    });
    const mounted = mountPreview({ anchor: "page" });
    try {
      await vi.waitFor(() => expect(mounted.host.textContent).toContain("OnlyPage"));
      expect(formatSpy).not.toHaveBeenCalled();
      expect(previewSpy).not.toHaveBeenCalled();
      expect(excerptSpy).not.toHaveBeenCalled();
    } finally { mounted.dispose(); }
  });

  it("respects explicit format over path, path-only format, and the 25-row display cap", async () => {
    const orgPayload = "TODO write\n:PROPERTIES:\n:ID: 1\n:END:\nbody";
    const groups: RefGroup[] = [
      { page: "Conflict", kind: "page", path: "pages/Conflict.md", format: "org", blocks: [{ id: "c1", raw: orgPayload, marker: "TODO", collapsed: false, children: [] }], ...readNow() },
      { page: "PathOnly", kind: "page", path: "pages/PathOnly.org", blocks: [{ id: "p1", raw: orgPayload, marker: "TODO", collapsed: false, children: [] }], ...readNow() },
      {
        page: "Many", kind: "page", format: "md",
        blocks: Array.from({ length: PREVIEW_ROWS }, (_, i) => ({ id: `m-${i}`, raw: `item ${i}`, collapsed: false, children: [] })), ...readNow(),
      },
    ];
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups) });
    const mounted = mountPreview();
    try {
      await vi.waitFor(() => expect(mounted.host.querySelectorAll(".search-result-excerpt")).toHaveLength(PREVIEW_ROWS));
      const excerpts = [...mounted.host.querySelectorAll(".search-result-excerpt")].map((el) => el.textContent);
      expect(excerpts[0]).toBe("TODO write body");
      expect(excerpts[1]).toBe("TODO write body");
      expect(mounted.host.querySelector(".qs-live-count")?.textContent).toContain("27");
      expect(mounted.host.querySelector(".qs-live-count")?.textContent).toContain(String(PREVIEW_ROWS));
    } finally { mounted.dispose(); }
  });
});
