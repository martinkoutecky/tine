import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../backend";
import { EmbedMacro } from "../components/EmbedMacro";
import { Sidebar } from "../components/Sidebar";
import { pageForMissingTarget } from "../components/pageLoadRecovery";
import { resetStore } from "../document";
import { setGraphMeta } from "../graphSession";
import { setJournalFormats } from "../journal";
import { openJournalDay } from "../journalsNavigation";
import { current, open, resetPaneLayoutToSingle } from "../navigation";
import { refreshPageIndex, resetPageIndex } from "../pageIndex";
import { testPublishedBackend } from "../publishedBackend.methods.test.support";
import { openPublishedPermalink, publishedPermalinkForWorkspace, replacePublishedPermalink } from "../publishedPermalink";
import { publishNames } from "../tests/namePublication.test.support";
import { clearRecent, resetLeftSidebarSections } from "../ui";
import { PageRef } from "./inline";

afterEach(() => {
  clearRecent();
  resetStore();
  resetPaneLayoutToSingle();
  resetPageIndex();
  setGraphMeta(null);
  setJournalFormats(null, null);
  vi.useRealTimers();
  vi.restoreAllMocks();
  document.body.replaceChildren();
});

it.each([
  ["yyyy-MM", "2026_01_04", "2026-01"],
  ["MM-dd", "2025_01_05", "01-05"],
  ["EEEE", "2026_01_12", "Monday"],
  ["yyyy-MM EEEE", "2026_01_12", "2026-01 Monday"],
  [null, "2026_01_04", "Jan 5th, 2026"],
] as const)("reopens the journal shown by source controls under %s", async (format, twin, label) => {
  const date = "2026-01-05";
  const path = "journals/2026_01_05.md";
  const body = "Selected journal body";
  const unwritten = 20260119;
  const files = {
    ...(format ? { "logseq/config.edn": `{:journal/page-title-format "${format}"}` } : {}),
    [`journals/${twin}.md`]: "- Other journal body\n",
    [path]: `alias:: Launch day\n\n- ${body}\n`,
    [`pages/${label}.md`]: "- Ordinary body\n",
    "pages/Alias owner.md": `alias:: [[${label}]]\n\n- Alias body\n`,
  };
  const reads = testPublishedBackend(files);
  const loaded = await reads.loadGraph("");
  if (loaded.kind !== "loaded") throw new Error("Publication did not load");
  setJournalFormats(loaded.meta.journal_page_title_format, loaded.meta.journal_file_name_format);
  const publication = await publishNames(files, date);
  vi.spyOn(backend(), "pageInventory").mockImplementation(reads.pageInventory);
  vi.spyOn(backend(), "getPage").mockImplementation(reads.getPage);
  vi.spyOn(backend(), "getPageByPath").mockImplementation(reads.getPageByPath);
  vi.spyOn(backend(), "journalDay").mockImplementation(reads.journalDay);
  vi.spyOn(backend(), "pageIcons").mockResolvedValue({});
  await refreshPageIndex();
  resetPaneLayoutToSingle();
  resetLeftSidebarSections();
  clearRecent();
  const host = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <>
    <div id="source-link"><PageRef name={date} /></div>
    <div id="proposal-link"><PageRef name="2026-01-19" day={unwritten} /></div>
    <EmbedMacro body={`embed [[${date}]]`} />
    <Sidebar />
  </>, host);
  const router = current();
  const originalUrl = window.location.href;
  const away = () => router.openRoute({ kind: "journals" });
  const control = (selector: string) => {
    const element = document.querySelector<HTMLElement>(selector);
    if (!element) throw new Error(`Missing ${selector}`);
    return element;
  };
  const checkFile = (name: string) => expect.soft(router.route(), name).toMatchObject({ kind: "page", path });
  try {
    const link = control("#source-link a");
    for (const selector of [".peek-source-title", ".peek-open-source"]) {
      away();
      vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
      link.dispatchEvent(Object.assign(new Event("pointerenter"), { pointerType: "mouse" }));
      await vi.advanceTimersByTimeAsync(1_000);
      vi.useRealTimers();
      await vi.waitFor(() => expect(control(".peek-popup").textContent).toContain(body));
      control(selector).click();
      checkFile(selector);
    }

    await vi.waitFor(() => expect(host.querySelector(".embed-page")?.textContent).toContain(body));
    for (const selector of [".embed-page-header a", ".embed-action-source"]) {
      away();
      control(selector).click();
      checkFile(selector);
    }

    away();
    link.click();
    checkFile("inline link");
    const written = await publishedPermalinkForWorkspace(1, 1, router.route(), undefined, reads);
    expect(written?.kind).toBe("page");
    if (!written) throw new Error("No address written");
    replacePublishedPermalink(written);
    if (format === null) expect(window.location.hash).toBe("#/page/Jan%205th%2C%202026");
    away();
    expect.soft(await openPublishedPermalink(window.location.hash, router, reads, open, () => true))
      .toMatchObject({ status: "opened", route: { path } });
    link.click();
    away();
    control("#sidebar-recent-list .nav-page").click();
    checkFile("file-backed Recent");

    const proposal = { kind: "page", pageKind: "journal", day: unwritten, path: "journals/2026_01_19.md", proposed: true };
    for (const selector of [".peek-source-title", ".peek-open-source"]) {
      away();
      vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
      control("#proposal-link a").dispatchEvent(Object.assign(new Event("pointerenter"), { pointerType: "mouse" }));
      await vi.advanceTimersByTimeAsync(1_000);
      vi.useRealTimers();
      await vi.waitFor(() => expect(control(selector)).toBeTruthy());
      control(selector).click();
      expect.soft(router.route(), selector).toMatchObject(proposal);
    }
    await openJournalDay(unwritten, "here", router);
    expect(router.route()).toMatchObject(proposal);
    if (format === "yyyy-MM") {
      expect(await publishedPermalinkForWorkspace(1, 1, router.route(), undefined, reads))
        .toEqual({ kind: "page", page: "2026_01_19" });
    }
    away();
    control("#sidebar-recent-list .nav-page").click();
    await vi.waitFor(() => {
      const route = router.route();
      const draft = route.kind === "page" && route.path === undefined ? pageForMissingTarget(route) : undefined;
      const opened = draft && "day" in draft && "proposalPath" in draft
        ? { day: draft.day, path: draft.proposalPath }
        : route;
      expect(opened, "fileless Recent").toMatchObject({ day: proposal.day, path: proposal.path });
    });
  } finally {
    window.history.replaceState(window.history.state, "", originalUrl);
    dispose();
    publication.close();
  }
});
