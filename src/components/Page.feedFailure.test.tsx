import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { JSX } from "solid-js";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { resetStore } from "../document";
import { PageView, reloadJournalsFeedFromStart } from "../render/Page";
import { resetTabsToJournals, restoreSession } from "../navigation/router";
import { graphEpoch, setGraphMeta } from "../graphSession";
import { invalidateBinding } from "../binding";
import { toasts, setToasts } from "../toasts";
import { journalClock, journalTitle, localDayKey } from "../journal";
import type { GraphMeta, JournalFeedPage, TemplateDto } from "../types";

beforeAll(async () => { await initParser(); });
afterEach(async () => {
  // Each case owns a fresh graph. Settle shared deferred refresh state before
  // restoring the mock backend; otherwise the next mount inherits its retry.
  setGraphMeta(null);
  invalidateBinding();
  vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({
    upcoming: [], pages: [], next_before_day: null, done: true, view_rev: "1", as_of_day: localDayKey(),
  });
  await reloadJournalsFeedFromStart({ graphEpoch: graphEpoch(), isLive: () => true });
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.restoreAllMocks();
  resetStore();
  setGraphMeta(null);
  document.body.innerHTML = "";
  resetTabsToJournals();
  setToasts([]);
});
function mount(node: () => JSX.Element): { root: HTMLDivElement; dispose: () => void } {
  const root = document.createElement("div");
  document.body.appendChild(root);
  return { root, dispose: render(node, root) };
}

function emptyTodayFeed(): JournalFeedPage {
  const day = localDayKey(), name = journalTitle(journalClock.now());
  return { upcoming: [], pages: [], next_before_day: null, done: true, view_rev: "1", as_of_day: day,
    today: { id: "journals/today.md", name, title: name, day, proposed: true, kind: "journal", pre_block: null, blocks: [] } };
}

describe("journal feed read failures (GH #385, master d6024bac3aad)", () => {
  it("paints the replacement startup surface immediately while template lookup waits for Ready (GH #671)", async () => {
    setGraphMeta({ root: "/private/graph", default_journal_template: "Private template" } as GraphMeta);
    let resolveTemplates!: (templates: TemplateDto[]) => void;
    const listTemplates = vi.spyOn(backend(), "listTemplates").mockImplementation(
      () => new Promise((resolve) => { resolveTemplates = resolve; }),
    );
    const read = vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(emptyTodayFeed());
    const first = mount(() => <PageView />);
    await vi.waitFor(() => expect(first.root.querySelector(".journal-title")).not.toBeNull());
    expect(listTemplates).toHaveBeenCalledTimes(1);
    first.dispose();
    const replacement = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(replacement.root.querySelector(".journal-title")).not.toBeNull());
      expect(replacement.root.textContent).not.toContain("Journal feed read failed");
      expect(read).toHaveBeenCalled();
      resolveTemplates([]);
      await Promise.resolve();
    } finally {
      replacement.dispose();
    }
  });

  it("keeps transferred startup work owned through the feed read when the first surface is replaced (GH #671)", async () => {
    setGraphMeta({ root: "/private/graph", default_journal_template: "Private template" } as GraphMeta);
    vi.spyOn(backend(), "listTemplates").mockResolvedValue([]);
    let resolveFeed!: (feed: import("../types").JournalFeedPage) => void;
    const read = vi.spyOn(backend(), "journalFeedPage").mockImplementation(() => new Promise((resolve) => { resolveFeed = resolve; }));
    const first = mount(() => <PageView />);
    await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(1));
    first.dispose();
    const replacement = mount(() => <PageView />);
    try {
      await Promise.resolve();
      resolveFeed(emptyTodayFeed());
      await vi.waitFor(() => expect(replacement.root.querySelector(".journal-title")).not.toBeNull());
      expect(replacement.root.textContent).not.toContain("Journal feed read failed");
      expect(read).toHaveBeenCalledTimes(1);
    } finally { replacement.dispose(); }
  });

  it("records template errors without leaking the template name or graph path (GH #671)", async () => {
    setGraphMeta({ root: "/private/graph", default_journal_template: "Private template" } as GraphMeta);
    vi.spyOn(backend(), "listTemplates").mockRejectedValueOnce(new Error("Couldn't read Private template in /private/graph"));
    const diagnostic = vi.spyOn(backend(), "diagnosticFrontendEvent").mockResolvedValue();
    const read = vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(emptyTodayFeed());
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.querySelector(".journal-title")).not.toBeNull());
      await vi.waitFor(() => expect(diagnostic).toHaveBeenCalledWith("journal_feed", {
        journalFeedReason: "template-error", journalFeedCause: "other-rejection",
      }));
      expect(read).toHaveBeenCalledTimes(1);
      expect(JSON.stringify(diagnostic.mock.calls)).not.toContain("Private template");
      expect(JSON.stringify(diagnostic.mock.calls)).not.toContain("/private/graph");
    } finally { mounted.dispose(); }
  });

  it("shows the journals and reports the template when today's template step fails (GH #811)", async () => {
    setGraphMeta({ root: "/private/graph", default_journal_template: "Private template" } as GraphMeta);
    // Android 0.9.0-beta.1: the template's save of today's page never published.
    vi.spyOn(backend(), "listTemplates").mockRejectedValueOnce(new Error("Couldn't save “Oct 30th, 2026” to disk."));
    const diagnostic = vi.spyOn(backend(), "diagnosticFrontendEvent").mockResolvedValue();
    const read = vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({
      upcoming: [], pages: [{
        id: "journals/2026_10_29.md", name: "Oct 29th, 2026", kind: "journal", title: "Oct 29th, 2026", pre_block: null,
        blocks: [{ id: "b", raw: "an earlier day", collapsed: false, children: [] }],
      }],
      next_before_day: null, done: true, view_rev: "1", as_of_day: localDayKey(),
    });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.querySelector(".journal-title")).not.toBeNull());
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("an earlier day"));
      expect(mounted.root.textContent).not.toContain("Couldn't open this page");
      expect(read).toHaveBeenCalledTimes(1);
      await vi.waitFor(() => expect(toasts()).toEqual([expect.objectContaining({
        kind: "error",
        message: expect.stringContaining("Couldn't add the journal template to today's page: Error: Couldn't save “Oct 30th, 2026” to disk."),
      })]));
      expect(diagnostic).toHaveBeenCalledWith("journal_feed", { journalFeedReason: "template-error", journalFeedCause: "other-rejection" });
      expect(diagnostic).not.toHaveBeenCalledWith("journal_feed", { journalFeedReason: "route-unpublished" });
    } finally { mounted.dispose(); }
  });

  it("records a repeated native/frontend day mismatch (GH #671)", async () => {
    vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({
      upcoming: [], pages: [], next_before_day: null, done: true, view_rev: "1", as_of_day: localDayKey() - 1,
    });
    const diagnostic = vi.spyOn(backend(), "diagnosticFrontendEvent").mockResolvedValue();
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("Journal feed read failed"));
      expect(diagnostic).toHaveBeenCalledWith("journal_feed", { journalFeedReason: "day-mismatch" });
    } finally { mounted.dispose(); }
  });

  it("drops stale template work across midnight without blanking or failing the feed (GH #671)", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    setGraphMeta({ root: "/private/graph", default_journal_template: "Private template" } as GraphMeta);
    const dayRead = vi.spyOn(backend(), "journalDay");
    vi.spyOn(backend(), "listTemplates").mockImplementationOnce(async () => {
      vi.setSystemTime(Date.now() + 86_400_000);
      return [{ name: "Private template", page: "Templates", kind: "page", blocks: [{ id: "t", raw: "Body", collapsed: false, children: [] }] }];
    });
    vi.spyOn(backend(), "journalFeedPage").mockImplementation(async () => emptyTodayFeed());
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.querySelector(".journal-title")).not.toBeNull());
      expect(mounted.root.textContent).not.toContain("Journal feed read failed");
      expect(dayRead).not.toHaveBeenCalled();
    } finally { mounted.dispose(); }
  });

  it("a failed session read leaves the initial journal feed available (GH #671)", async () => {
    vi.spyOn(backend(), "loadSession").mockRejectedValue(new Error("no app-data dir"));
    vi.spyOn(backend(), "journalFeedPage").mockResolvedValue(emptyTodayFeed());
    const mounted = mount(() => <PageView />);
    try {
      await restoreSession();
      await vi.waitFor(() => expect(mounted.root.querySelector(".journal-title")).not.toBeNull());
      expect(mounted.root.textContent).not.toContain("Couldn't open this page");
    } finally { mounted.dispose(); }
  });

  it("surfaces an initial feed read failure instead of claiming the graph has no journals", async () => {
    const diagnostic = vi.spyOn(backend(), "diagnosticFrontendEvent").mockResolvedValue();
    vi.spyOn(backend(), "journalFeedPage").mockRejectedValue(new Error("iCloud journal read failed"));
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(mounted.root.textContent).toContain("iCloud journal read failed"));
      expect(mounted.root.textContent).toContain("Couldn't open this page");
      expect(mounted.root.textContent).not.toContain("No journal entries found");
      expect(diagnostic).toHaveBeenCalledWith("journal_feed", { journalFeedReason: "feed-error", journalFeedCause: "other-rejection" });
      expect(JSON.stringify(diagnostic.mock.calls)).not.toContain("iCloud journal read failed");
    } finally {
      mounted.dispose();
    }
  });

  // og C5 P2 (I-22): a journal the backend skipped is named, never silently absent.
  it("reports journals the backend skipped as unreadable", async () => {
    vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({
      upcoming: [], pages: [], next_before_day: null, done: true, view_rev: "1", as_of_day: localDayKey(),
      unreadable: ["journals/2026_01_02.md: stream did not contain valid UTF-8"],
    });
    const mounted = mount(() => <PageView />);
    try {
      await vi.waitFor(() => expect(toasts()).toEqual([
        expect.objectContaining({ kind: "error", message: expect.stringContaining("journals/2026_01_02.md") }),
      ]));
    } finally {
      mounted.dispose();
    }
  });
});
