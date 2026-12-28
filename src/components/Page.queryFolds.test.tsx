import { readNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { PageView } from "../render/Page";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { loadedPage, node, resetStore } from "../document";
import { resetTabsToJournals } from "../navigation/router";
import { journalClock, journalTitle } from "../journal";
import { graphMeta, setGraphMeta } from "../graphSession";
import { pref } from "../prefs";
import type { GraphMeta, PageRead } from "../types";
import { backendReadsQueries, blockRunResult } from "../tests/queryReadingsTestkit";
import { resetSharedQueryResultsForTests } from "../query/queryResultCache";
import { locateSectionsPages } from "../journalSections";

vi.mock("../journalSections", async (importOriginal) => ({
  ...await importOriginal<typeof import("../journalSections")>(),
  locateSectionsPages: vi.fn(async (): Promise<string[]> => []),
}));

beforeAll(initParser);
afterEach(() => {
  resetStore(); resetTabsToJournals(); setGraphMeta(null); resetSharedQueryResultsForTests();
  localStorage.clear(); vi.restoreAllMocks(); document.body.replaceChildren();
});

const QUERY = "{{query (task TODO)}}";
const tick = async () => { for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0)); };

function mount(options: { sections?: PageRead["blocks"]; readOnly?: boolean; day?: string } = {}) {
  const today = options.day ?? journalTitle(journalClock.now());
  backendReadsQueries({ "(task TODO)": { form: "(task TODO)" } });
  vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({ upcoming: [], pages: [{
    id: "journals/today.md", name: today, title: today, day: journalClock.shown(), kind: "journal", pre_block: null, blocks: [],
  }], view_rev: "1", as_of_day: journalClock.shown(), next_before_day: null, done: true });
  vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult([
    { page: "Tasks", kind: "page", blocks: [{ id: "hit", raw: "TODO A result", collapsed: false, children: [] }], ...readNow() }]) });
  if (options.sections) {
    vi.mocked(locateSectionsPages).mockResolvedValue(["Sections"]);
    vi.spyOn(backend(), "getPage").mockResolvedValue({ id: "pages/Sections.md", name: "Sections", title: "Sections", kind: "page",
      pre_block: "tine.journal-sections:: true", blocks: options.sections, ...readNow(),
      ...(options.readOnly ? { read_only: true } : {}) } as PageRead);
    setGraphMeta({ session_id: "g1", disable_scheduled_and_deadline_query: true, default_journal_queries: [] } as unknown as GraphMeta);
  } else {
    vi.mocked(locateSectionsPages).mockResolvedValue([]);
    setGraphMeta({ session_id: "g1", disable_scheduled_and_deadline_query: true, default_journal_queries: [{ title: "Tasks", body: "query (task TODO)", error: null }] } as unknown as GraphMeta);
  }
  const host = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <PageView />, host);
  return { host, dispose };
}
const sections = (first = QUERY) => [
  { id: "s1", raw: first, collapsed: first.includes("collapsed"), children: [] },
  { id: "s2", raw: QUERY, collapsed: false, children: [] },
];
const arrows = (host: HTMLElement) => [...host.querySelectorAll<HTMLElement>(".query-collapse")];
const folded = (host: HTMLElement) => arrows(host).map((a) => a.classList.contains("collapsed"));

it("a journal section folds with its own block on the sections page, and is not mounted again (GH #957)", async () => {
  const view = mount({ sections: sections() });
  try {
    await vi.waitFor(() => expect(arrows(view.host)).toHaveLength(2));
    await tick();
    const first = arrows(view.host)[0];
    first.click();
    await tick();
    expect(folded(view.host)).toEqual([true, false]);
    expect(node("s1").raw).toContain("collapsed:: true");
    expect(node("s2").raw).toBe(QUERY);
    expect(arrows(view.host)[0]).toBe(first);
    expect(pref("queryCollapsed", graphMeta())).toEqual({});
    first.click();
    await tick();
    expect(node("s1").raw).not.toContain("collapsed");
  } finally { view.dispose(); }
});

it("a section folded on its page opens folded in the journal, on any day", async () => {
  const view = mount({ sections: sections(`${QUERY}\ncollapsed:: true`), day: "Jan 1st, 2030" });
  try {
    await vi.waitFor(() => expect(folded(view.host)).toEqual([true, false]));
    expect(loadedPage("Sections")).toBeTruthy();
  } finally { view.dispose(); }
});

it("a section of a read-only sections page folds in memory only", async () => {
  const view = mount({ sections: sections(), readOnly: true });
  try {
    await vi.waitFor(() => expect(arrows(view.host)).toHaveLength(2));
    await tick();
    arrows(view.host)[0].click();
    await tick();
    expect(folded(view.host)).toEqual([true, false]);
    expect(node("s1").raw).toBe(QUERY);
  } finally { view.dispose(); }
});

it("a config.edn default query keeps its fold on this device across days and restarts (GH #957)", async () => {
  const first = mount({ day: "Jan 1st, 2030" });
  try {
    await vi.waitFor(() => expect(arrows(first.host)).toHaveLength(1));
    arrows(first.host)[0].click();
    expect(folded(first.host)).toEqual([true]);
  } finally { first.dispose(); }
  resetStore(); document.body.replaceChildren(); resetTabsToJournals();
  const next = mount({ day: "Jan 2nd, 2030" });
  try {
    await vi.waitFor(() => expect(folded(next.host)).toEqual([true]));
  } finally { next.dispose(); }
});
