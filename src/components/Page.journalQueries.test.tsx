import { readNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { PageView } from "../render/Page";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { node, resetStore } from "../document";
import { clearSelection, selectedIds, topSelected } from "../actions";
import { resetTabsToJournals } from "../navigation/router";
import { journalClock, journalTitle } from "../journal";
import { setGraphMeta } from "../graphSession";
import { agendaQuery, agendaTql, agendaDaysAhead, requestBlockReferences, setAgendaDaysAhead, setBlockReferencesRequest } from "../ui";
import type { GraphMeta, PageRead } from "../types";
import { backendReadsQueries, blockRunResult } from "../tests/queryReadingsTestkit";
import { resetSharedQueryResultsForTests } from "../query/queryResultCache";
import { installKeybindings } from "../actions/keybindings";
import { locateSectionsPages } from "../journalSections";
import * as cut from "../actions/cut";

vi.mock("../journalSections", async (importOriginal) => ({
  ...await importOriginal<typeof import("../journalSections")>(),
  locateSectionsPages: vi.fn(async (): Promise<string[]> => []),
}));

beforeAll(initParser);
it("the internal agenda uses the shared TQL builder for negative, zero and positive windows", () => {
  for (const ahead of [-2, 0, 2]) {
    setGraphMeta({ scheduled_future_days: ahead } as GraphMeta);
    expect(agendaQuery()).toBe(`tine-query ${agendaTql()}`);
    expect(agendaTql()).toContain(`'${ahead < 0 ? "" : "+"}${ahead}d'`);
    expect(agendaTql()).toContain("not (task in ('DONE', 'CANCELED', 'CANCELLED'))");
  }
});
afterEach(() => { resetStore(); resetTabsToJournals(); setGraphMeta(null); resetSharedQueryResultsForTests(); vi.restoreAllMocks(); document.body.replaceChildren(); });

const journalSurfaces = [
  { surface: "agenda", shell: ".agenda-block" },
  { surface: "configured query", shell: ".today-queries:not(.today-sections) .default-journal-query" },
  { surface: "Journals Sections query", shell: ".today-sections .default-journal-query" },
  { surface: "inline block references", shell: ".block-references" },
];

const removalKeys = ["Delete", "Backspace", "Cut"];

it.each(["config diagnostic", "Sections lookup error", "Sections read error", "pending query groups"].flatMap(
  zone => removalKeys.map(action => ({ zone, action })),
))("leaves Ctrl+A and $action native on the journal $zone", async ({ zone, action }) => {
  const today = journalTitle(journalClock.now());
  const body = { id: "body", raw: "Keep this day", collapsed: false, children: [] };
  const task = { id: "task", raw: "TODO Keep this source", collapsed: false, children: [] };
  const source: PageRead = { id: "pages/Tasks.md", name: "Tasks", title: "Tasks", kind: "page", pre_block: null, blocks: [task] };
  const pending = zone === "pending query groups";
  const diagnostic = zone === "config diagnostic";
  if (zone === "Sections lookup error") vi.mocked(locateSectionsPages).mockRejectedValueOnce(new Error("lookup failed"));
  if (zone === "Sections read error") {
    vi.mocked(locateSectionsPages).mockResolvedValueOnce(["Sections"]);
    vi.spyOn(backend(), "getPage").mockRejectedValue(new Error("read failed"));
  }
  setGraphMeta({
    disable_scheduled_and_deadline_query: true,
    journal_config_diagnostics: diagnostic ? ["Invalid config value"] : [],
    default_journal_queries: pending ? [{ title: "Tasks", body: "query (task TODO)", error: null }] : [],
  } as GraphMeta);
  if (pending) {
    vi.stubGlobal("requestAnimationFrame", () => 1);
    vi.stubGlobal("IntersectionObserver", class {
      constructor(private notify: IntersectionObserverCallback) {}
      observe(target: Element) {
        if (target.closest(".query-group")?.querySelector(".query-page")?.textContent === "Tasks" || target === document.querySelector(".query-group")) {
          queueMicrotask(() => this.notify([{ target, isIntersecting: true } as IntersectionObserverEntry], this as unknown as IntersectionObserver));
        }
      }
      unobserve() {}
      disconnect() {}
    });
    backendReadsQueries({ "(task TODO)": { form: "(task TODO)" } });
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult([
      { page: source.name, kind: source.kind, path: source.id, blocks: [task], ...readNow() },
      ...Array.from({ length: 32 }, (_, i) => ({ page: `Source ${i}`, kind: source.kind, blocks: [{ ...task, id: `task-${i}` }], ...readNow() })),
    ]) });
    vi.spyOn(backend(), "getPageByPath").mockImplementation(async path => path === source.id ? source : null);
  }
  vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({ upcoming: [], pages: [{
    id: "journals/today.md", name: today, title: today, day: journalClock.shown(), kind: "journal", pre_block: null, blocks: [body],
  }], view_rev: "1", as_of_day: journalClock.shown(), next_before_day: null, done: true });
  const write = vi.spyOn(backend(), "writeRich").mockResolvedValue(undefined);
  const cuts = vi.spyOn(cut, "cutBlocks");
  const host = document.body.appendChild(document.createElement("div"));
  const uninstall = installKeybindings();
  const dispose = render(() => <PageView />, host);
  const press = (key: string, ctrlKey = false) => {
    const event = new KeyboardEvent("keydown", { key, ctrlKey, bubbles: true, cancelable: true });
    host.dispatchEvent(event);
    return event.defaultPrevented;
  };
  try {
    const selector = diagnostic ? ".config-diagnostic" : pending ? ".query-pending-groups" : ".resource-failure";
    const at = await vi.waitFor(() => {
      const target = host.querySelector<HTMLElement>(selector);
      expect(target).toBeTruthy();
      if (pending) expect(node(task.id)?.raw).toBe(task.raw);
      return target!;
    });
    at.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
    at.dispatchEvent(new MouseEvent("pointerup", { bubbles: true, button: 0 }));
    at.click();
    const select = press("a", true);
    const roots = selectedIds();
    const remove = action === "Cut" ? press("x", true) : press(action);
    await cuts.mock.results.at(-1)?.value;
    expect({ select, roots, remove, body: node(body.id)?.raw }).toEqual({ select: false, roots: [], remove: false, body: body.raw });
    if (pending) expect(node(task.id)?.raw).toBe(task.raw);
    expect(write).not.toHaveBeenCalled();
  } finally {
    clearSelection();
    dispose();
    uninstall();
    vi.unstubAllGlobals();
  }
});

it.each(journalSurfaces.flatMap(surface => removalKeys.map(action => ({ ...surface, action }))))(
  "keeps the journal body after Ctrl+A on $surface chrome and $action", async ({ surface, shell, action }) => {
    const today = journalTitle(journalClock.now());
    const uuid = "1d5ea000-0000-4000-a000-000000000001";
    const body = { id: "journal-body", raw: `Keep these notes\nid:: ${uuid}`, collapsed: false, children: [] };
    const task = { id: "task", raw: "TODO A result from another page", collapsed: false, children: [] };
    const source: PageRead = {
      id: "pages/Tasks.md", name: "Tasks", title: "Tasks", kind: "page", pre_block: null, blocks: [task],
    };
    const otherTask = { ...task, id: "other-task", raw: "TODO Another result" };
    const otherSource: PageRead = { ...source, id: "pages/Other.md", name: "Other", blocks: [otherTask] };
    const sections: PageRead = {
      ...source, id: "pages/Sections.md", name: "Sections", title: "Sections", blocks: [{ ...task, id: "section", raw: "{{query (task TODO)}}" }],
    };
    const group = { page: source.name, kind: source.kind, path: source.id, blocks: [task], ...readNow() };
    const otherGroup = { page: otherSource.name, kind: otherSource.kind, path: otherSource.id, blocks: [otherTask], ...readNow() };
    if (surface === "Journals Sections query") vi.mocked(locateSectionsPages).mockResolvedValueOnce([sections.name]);
    setGraphMeta({
      disable_scheduled_and_deadline_query: surface !== "agenda",
      default_journal_queries: surface === "configured query" ? [{ title: "Tasks", body: "query (task TODO)", error: null }] : [],
    } as GraphMeta);
    backendReadsQueries({ "(task TODO)": { form: "(task TODO)" }, [agendaTql()]: { form: agendaTql(), kind: "tql" } });
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult([group, otherGroup]) });
    vi.spyOn(backend(), "getBlockReferrers").mockResolvedValue({ rev: "0", answer: [group] });
    vi.spyOn(backend(), "getPage").mockImplementation(async name => [sections, source].find(page => page.name === name) ?? null);
    vi.spyOn(backend(), "getPageByPath").mockImplementation(async path => [source, otherSource].find(page => page.id === path) ?? null);
    vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({ upcoming: [], pages: [{
      id: "journals/today.md", name: today, title: today, day: journalClock.shown(), kind: "journal", pre_block: null, blocks: [body],
    }], view_rev: "1", as_of_day: journalClock.shown(), next_before_day: null, done: true });
    const submit = vi.spyOn(backend(), "pageSubmit");
    const write = vi.spyOn(backend(), "writeRich").mockResolvedValue(undefined);
    const cutBlocks = vi.spyOn(cut, "cutBlocks");
    const host = document.createElement("div");
    host.tabIndex = -1;
    document.body.append(host);
    const uninstallKeys = installKeybindings();
    const dispose = render(() => <PageView />, host);
    const press = (key: string, ctrlKey = false) => {
      const event = new KeyboardEvent("keydown", { key, ctrlKey, bubbles: true, cancelable: true });
      host.dispatchEvent(event);
      return event.defaultPrevented;
    };
    const click = (at: Element) => {
      at.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
      at.dispatchEvent(new MouseEvent("pointerup", { bubbles: true, button: 0 }));
      at.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1 }));
    };
    const references = surface === "inline block references";
    try {
      if (references) requestBlockReferences(uuid);
      const area = await vi.waitFor(() => {
        const region = host.querySelector(shell);
        expect(region?.querySelector(`.ls-block:not(.ref-block)[data-block-id="${task.id}"]`)).toBeTruthy();
        if (!references) expect(node(otherTask.id)?.raw).toBe(otherTask.raw);
        return region!;
      });
      const chrome = references ? [".block-references-inner", ".block-references-header"] : [".query-header", ".query-count", ".query-results-region"];
      const zones = [area, ...chrome.map(selector => area.querySelector(selector)!)];
      const offset = removalKeys.indexOf(action);
      host.focus();
      for (const at of [...zones.slice(offset), ...zones.slice(0, offset)]) {
        click(at);
        const select = press("a", true);
        const remove = action === "Cut" ? press("x", true) : press(action);
        await cutBlocks.mock.results.at(-1)?.value;
        expect({ select, remove, body: node(body.id)?.raw, selected: selectedIds() }).toEqual({
          select: false, remove: false, body: body.raw, selected: [],
        });
        expect(node(task.id)?.raw).toBe(task.raw);
        if (!references) expect(node(otherTask.id)?.raw).toBe(otherTask.raw);
      }
      expect(write).not.toHaveBeenCalled();
      expect(submit).not.toHaveBeenCalled();
      const card = area.querySelector(`[data-block-id="${task.id}"]`)!.closest(references ? ".reference-group" : ".query-group")!;
      click(card);
      expect(press("a", true)).toBe(true);
      expect(topSelected()).toEqual([task.id]);
      expect(press("c", true)).toBe(true);
      const [text, html] = write.mock.lastCall!;
      expect(text).toBe(`- ${task.raw}`);
      expect(new DOMParser().parseFromString(html, "text/html").querySelector("body > ul > li")?.textContent).toBe(task.raw);
      expect(selectedIds()).toEqual([]);
      click(card);
      expect(press("a", true)).toBe(true);
      expect(action === "Cut" ? press("x", true) : press(action)).toBe(true);
      await cutBlocks.mock.results.at(-1)?.value;
      expect(node(task.id)).toBeUndefined();
      expect(node(body.id)?.raw).toBe(body.raw);
      if (!references) expect(node(otherTask.id)?.raw).toBe(otherTask.raw);
    } finally {
      clearSelection();
      setBlockReferencesRequest(null);
      dispose();
      uninstallKeys();
    }
  },
);

it("renders independent configured queries before today's agenda and applies a live config edit", async () => {
  const today = journalTitle(journalClock.now());
  const pages: PageRead[] = [today, "Sep 20th, 2026"].map((name, i) => ({
    id: `journals/jq-${i}.md`, name, title: name, day: i === 0 ? journalClock.shown() : 20260920, kind: "journal", pre_block: null,
    blocks: [{ id: `jq-${i}`, raw: `Body ${i}`, collapsed: false, children: [] }],
  }));
  vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({ upcoming: [], pages, view_rev: "1", as_of_day: journalClock.shown(), next_before_day: null, done: true });
  const meta = { scheduled_future_days: 12, default_journal_queries: [
    { title: "First", body: "query (task TODO)", error: null },
    { title: "Broken", body: "", error: "Invalid journal query" },
    { title: "Last", body: "query (task DOING)", error: null },
  ], journal_config_diagnostics: ["Invalid config value"] } as unknown as GraphMeta;
  setGraphMeta(meta);
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <PageView />, host);
  try {
    await vi.waitFor(() => expect(host.querySelectorAll(".default-journal-query")).toHaveLength(3));
    const days = host.querySelectorAll(".page-section");
    expect(days[1].querySelector(".default-journal-query")).toBeNull();
    expect(host.textContent).toContain("Invalid journal query");
    expect(host.textContent).toContain("Invalid config value");
    expect(host.querySelector(".today-queries")!.compareDocumentPosition(host.querySelector(".agenda-block")!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(agendaQuery()).toContain("+12d");
    setGraphMeta({ ...meta, disable_scheduled_and_deadline_query: true, scheduled_future_days: 0, default_journal_queries: [] });
    await vi.waitFor(() => expect(host.querySelector(".agenda-block")).toBeNull());
    expect(host.querySelector(".default-journal-query")).toBeNull();
    expect(agendaQuery()).toContain("+0d");
  } finally { dispose(); }
});

it("keeps supported simple and advanced results usable beside an unsupported query, with collapse", async () => {
  const today = journalTitle(journalClock.now());
  const advanced = '{:query [:find (pull ?b [*]) :where [?b :block/marker "TODO"]] :inputs [] :collapsed? true}';
  const unsupported = '{:query [:find ?b :where (graph-code ?b)]}';
  backendReadsQueries({
    "(task TODO)": { form: "(task TODO)" },
    [advanced]: { form: advanced, kind: "advanced", opts: "{:collapsed? true}" },
    [unsupported]: { form: unsupported, kind: "advanced" },
  });
  vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({ upcoming: [], pages: [{
    id: "journals/today.md", name: today, title: today, day: journalClock.shown(), kind: "journal", pre_block: null, blocks: [],
  }], view_rev: "1", as_of_day: journalClock.shown(), next_before_day: null, done: true });
  const run = vi.spyOn(backend(), "queryRun").mockImplementation(async query => {
    const source = "original" in query.source ? query.source.original : "";
    if (source === unsupported) return { rev: "0", answer: blockRunResult([], { supported: false, ignored: ["graph-code"] }) };
    return { rev: "0", answer: blockRunResult([{ page: "Tasks", kind: "page", blocks: [{
      id: source === advanced ? "advanced-hit" : "simple-hit",
      raw: source === advanced ? "TODO Advanced result" : "TODO Simple result",
      collapsed: false, children: [],
    }], ...readNow() }]) };
  });
  setGraphMeta({ disable_scheduled_and_deadline_query: true, default_journal_queries: [
    { title: "Simple", body: "query (task TODO)", error: null },
    { title: "Unsupported", body: `query ${unsupported}`, error: null },
    { title: "Advanced", body: `query ${advanced}`, error: null },
  ] } as GraphMeta);
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <PageView />, host);
  try {
    await vi.waitFor(() => expect(host.textContent).toContain("Simple result"));
    await vi.waitFor(() => expect(host.textContent).toContain("Tine can't run this query from config.edn yet"));
    const regions = host.querySelectorAll(".default-journal-query");
    expect(regions[2].textContent).toContain("Advanced");
    expect(regions[2].querySelector(".query-collapse.collapsed")).not.toBeNull();
    expect(regions[2].textContent).not.toContain("Advanced result");
    (regions[2].querySelector(".query-collapse") as HTMLElement).click();
    await vi.waitFor(() => expect(regions[2].textContent).toContain("Advanced result"));
    expect(run.mock.calls.every(([, , context]) => context?.current_page === today)).toBe(true);
    expect(host.textContent).toContain("Simple result");
  } finally { dispose(); }
});

it("leaves the device's days-ahead setting in charge when config.edn does not set :scheduled/future-days", () => {
  const before = agendaDaysAhead();
  try {
    setAgendaDaysAhead(21);
    setGraphMeta({ scheduled_future_days: null, default_journal_queries: [] } as unknown as GraphMeta);
    expect(agendaQuery()).toContain("+21d");
    setGraphMeta({ scheduled_future_days: 3, default_journal_queries: [] } as unknown as GraphMeta);
    expect(agendaQuery()).toContain("+3d");
  } finally { setAgendaDaysAhead(before); }
});

it("hides a default journal query with no results, as OG does, but keeps a refusal visible", async () => {
  // OG query.cljs: a built-in (config.edn :default-queries) query whose result
  // is empty renders nothing. A query Tine cannot run is not "empty".
  const today = journalTitle(journalClock.now());
  const advanced = '{:query [:find (pull ?b [*]) :where [?b :block/marker "NOW"]]}';
  const unsupported = '{:query [:find ?b :where (graph-code ?b)]}';
  backendReadsQueries({
    "(task TODO)": { form: "(task TODO)" },
    "(task LATER)": { form: "(task LATER)" },
    [advanced]: { form: advanced, kind: "advanced" },
    [unsupported]: { form: unsupported, kind: "advanced" },
  });
  vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({ upcoming: [], pages: [{
    id: "journals/today.md", name: today, title: today, day: journalClock.shown(), kind: "journal", pre_block: null, blocks: [],
  }], view_rev: "1", as_of_day: journalClock.shown(), next_before_day: null, done: true });
  vi.spyOn(backend(), "queryRun").mockImplementation(async query => {
    const source = "original" in query.source ? query.source.original : "";
    if (source === unsupported) return { rev: "0", answer: blockRunResult([], { supported: false, ignored: ["graph-code"] }) };
    if (source !== "(task LATER)") return { rev: "0", answer: blockRunResult([]) };
    return { rev: "0", answer: blockRunResult([{ page: "Tasks", kind: "page", blocks: [{
      id: "later-hit", raw: "LATER Kept result", collapsed: false, children: [],
    }], ...readNow() }]) };
  });
  setGraphMeta({ disable_scheduled_and_deadline_query: true, default_journal_queries: [
    { title: "Empty simple", body: "query (task TODO)", error: null },
    { title: "Empty advanced", body: `query ${advanced}`, error: null },
    { title: "Refused", body: `query ${unsupported}`, error: null },
    { title: "Kept", body: "query (task LATER)", error: null },
  ] } as GraphMeta);
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <PageView />, host);
  try {
    await vi.waitFor(() => expect(host.textContent).toContain("Kept result"));
    await vi.waitFor(() => expect(host.textContent).toContain("Tine can't run this query from config.edn yet"));
    await vi.waitFor(() => {
      expect(host.textContent).not.toContain("Empty simple");
      expect(host.textContent).not.toContain("Empty advanced");
    });
    const refusal = host.querySelector(".query-unsupported")!;
    expect(refusal.textContent).toContain("Refused");
    const details = refusal.querySelector("details")!;
    expect(details.open).toBe(false);
    expect(details.textContent).toContain("graph-code");
  } finally { dispose(); }
});
