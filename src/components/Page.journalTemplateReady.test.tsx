// Review HOLD 1 F1 (73b44d290): the named template lookup waits for Ready
// (C2747, D1/D-FT), so Journals must paint the feed without waiting for it and
// apply today's template once the named ask answers.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../backend";
import { initParser } from "../render/parse";
import { resetStore, setRaw, flushPage, loadedPage } from "../document";
import { bindTestHost } from "../document/host/wiring.test.support";
import { PageView, reloadJournalsFeedFromStart } from "./Page";
import { resetTabsToJournals } from "../navigation/router";
import { graphEpoch, setGraphMeta } from "../graphSession";
import { setToasts, toasts } from "../toasts";
import { journalClock, journalTitle, localDayKey } from "../journal";
import type { GraphMeta, JournalDayAnswer, JournalFeedPage, PageRead, TemplateDto } from "../types";

beforeAll(async () => { await initParser(); });

beforeEach(async () => {
  resetStore();
  await bindTestHost();
});

afterEach(async () => {
  setGraphMeta(null);
  vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({
    upcoming: [], pages: [], next_before_day: null, done: true, view_rev: "1", as_of_day: localDayKey(),
  });
  await reloadJournalsFeedFromStart({ graphEpoch: graphEpoch(), isLive: () => true });
  vi.restoreAllMocks();
  resetStore();
  setGraphMeta(null);
  document.body.innerHTML = "";
  resetTabsToJournals();
  setToasts([]);
});

function todaySpec() {
  const now = journalClock.now();
  const day = localDayKey(now);
  const name = journalTitle(now);
  const path = `journals/${Math.floor(day / 10000)}_${String(Math.floor((day % 10000) / 100)).padStart(2, "0")}_${String(day % 100).padStart(2, "0")}.md`;
  return { day, name, path };
}

function emptyTodayAndYesterday(): { feed: JournalFeedPage; dayAnswer: JournalDayAnswer; todayName: string } {
  const { day, name, path } = todaySpec();
  const todayPage: PageRead = {
    id: path, name, title: name, day, proposed: true, kind: "journal", pre_block: null, blocks: [],
  };
  const yesterday: PageRead = {
    id: "journals/2026_01_01.md", name: "Jan 1st, 2026", title: "Jan 1st, 2026", day: 20260101,
    rev: "y-rev", kind: "journal", pre_block: null,
    blocks: [{ id: "y-b1", raw: "Yesterday journal note", collapsed: false, children: [] }],
  };
  return {
    todayName: name,
    feed: {
      upcoming: [], pages: [yesterday], today: todayPage,
      next_before_day: null, done: true, view_rev: "1", as_of_day: day,
    },
    dayAnswer: {
      source: null, page: todayPage,
      journal: { day, proposed: true, unreadable: null },
    },
  };
}

describe("Journals feed with Ready-waiting daily template (F1)", () => {
  it("renders Journals while the named template lookup is held, then applies today's template when it answers", async () => {
    setGraphMeta({
      root: "/tmp/f1-graph",
      default_journal_template: "Daily",
      journal_page_title_format: "MMM do, yyyy",
      journal_file_name_format: "yyyy_MM_dd",
      preferred_format: "md",
    } as GraphMeta);
    const { feed, dayAnswer, todayName } = emptyTodayAndYesterday();
    vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(feed);
    vi.spyOn(backend(), "journalDay").mockResolvedValue(dayAnswer);
    let resolveTemplates!: (value: TemplateDto[]) => void;
    const listTemplates = vi.spyOn(backend(), "listTemplates").mockImplementation(
      () => new Promise<TemplateDto[]>((resolve) => { resolveTemplates = resolve; }),
    );
    const submit = vi.spyOn(backend(), "pageSubmit");

    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <PageView />, root);
    try {
      // While listTemplates("Daily") is still held (waiting for Ready), the
      // Journals feed must already be painted with today and earlier days.
      await vi.waitFor(() => {
        expect(root.querySelector(".page-loading")).toBeNull();
        expect(root.textContent).toContain("Yesterday journal note");
        expect(root.textContent).toContain(todayName);
      });
      await vi.waitFor(() => expect(listTemplates).toHaveBeenCalledWith("Daily"));
      expect(root.textContent).not.toContain("F1-TEMPLATE-SENTINEL");
      expect(submit).not.toHaveBeenCalled();

      // Release Ready: the template answers, appears in today's journal, and writes once.
      resolveTemplates([{
        name: "Daily", page: "Templates", kind: "page",
        blocks: [{ id: "t1", raw: "F1-TEMPLATE-SENTINEL", collapsed: false, children: [] }],
      }]);
      await vi.waitFor(() => expect(root.textContent).toContain("F1-TEMPLATE-SENTINEL"));
      expect(submit).toHaveBeenCalledTimes(1);
      expect(toasts()).toEqual([]);
    } finally {
      dispose();
    }
  });

  it("does not overwrite user notes saved into today while the named template lookup was held", async () => {
    setGraphMeta({
      root: "/tmp/f1-graph",
      default_journal_template: "Daily",
      journal_page_title_format: "MMM do, yyyy",
      journal_file_name_format: "yyyy_MM_dd",
      preferred_format: "md",
    } as GraphMeta);
    const { feed, dayAnswer, todayName } = emptyTodayAndYesterday();
    vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(feed);
    vi.spyOn(backend(), "journalDay").mockResolvedValue(dayAnswer);
    let resolveTemplates!: (value: TemplateDto[]) => void;
    const listTemplates = vi.spyOn(backend(), "listTemplates").mockImplementation(
      () => new Promise<TemplateDto[]>((resolve) => { resolveTemplates = resolve; }),
    );

    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <PageView />, root);
    try {
      await vi.waitFor(() => {
        expect(root.querySelector(".page-loading")).toBeNull();
        expect(root.textContent).toContain(todayName);
      });
      await vi.waitFor(() => expect(listTemplates).toHaveBeenCalledWith("Daily"));

      // User writes and saves a note in today while Ready is still held.
      const todayBlockId = loadedPage(todayName)!.roots[0];
      expect(todayBlockId).toBeTruthy();
      setRaw(todayBlockId, "User note typed before Ready");
      await flushPage(todayName);
      expect(root.textContent).toContain("User note typed before Ready");

      // Now Ready answers: user's note must stay, no template overwrite, no error toast.
      resolveTemplates([{
        name: "Daily", page: "Templates", kind: "page",
        blocks: [{ id: "t1", raw: "F1-TEMPLATE-SENTINEL", collapsed: false, children: [] }],
      }]);
      await new Promise((r) => setTimeout(r, 30));
      expect(root.textContent).toContain("User note typed before Ready");
      expect(root.textContent).not.toContain("F1-TEMPLATE-SENTINEL");
      expect(toasts()).toEqual([]);
    } finally {
      dispose();
    }
  });
});
