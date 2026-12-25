import { fromRow } from "../names";
import { flushChangeKeys } from "../changeKeys";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { flushPage, resetStore } from "../document";
import { bindHost } from "../document/host/wiring";
import { applyConfigDerivedState } from "../graph";
import {
  clearTransientLayersForTest,
  dismissTopTransient,
  registerTransientLayer,
} from "../actions/transientLayers";
import { CalendarJump } from "./CalendarJump";
import { bumpGraphEpoch, setGraphMeta } from "../graphSession";
import { applyChangeSummary } from "../changeSummary";
import { applySidebarSession, rightSidebar } from "../ui";
import { mainPaneRouter, resetTabsToJournals } from "../navigation/router";
import { GRAPH_CONFIG_DEFAULTS } from "../graphConfigDefaults.gen";
import { journalClock, journalTitle, setJournalFormats } from "../journal";
import { mockBackend } from "../backends/mock";
import { current } from "../navigation";
import { maybeEditorIn } from "../tests/editorDriver";
import { setToasts } from "../toasts";
import { PageView } from "../render/Page";

afterEach(() => {
  applySidebarSession({ right: false, items: [] });
  clearTransientLayersForTest();
  vi.restoreAllMocks();
  vi.useRealTimers();
  document.body.innerHTML = "";
});

function mountCalendar(count = 1) {
  vi.spyOn(backend(), "journalContentDays").mockResolvedValue([]);
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => (
    <>{Array.from({ length: count }, () => <CalendarJump />)}</>
  ), root);
  return { root, dispose };
}

function lowerSentinel(id: string) {
  let dismissals = 0;
  const unregister = registerTransientLayer({
    id,
    dismiss: () => { dismissals += 1; return true; },
  });
  return { unregister, dismissals: () => dismissals };
}

it("opens the selected file without a save and writes November 9 only after typing", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 10, 9, 12));
  const third = "journals/2026_11_03.md";
  const ninth = "journals/2026_11_09.md";
  const graph = mockBackend({ files: {
    "logseq/config.edn": '{:journal/page-title-format "yyyy-MM"}',
    [third]: "- November 3 entry\n",
    [ninth]: "- November 9 entry\n",
  } });
  const opened = await graph.loadGraph("");
  if (opened.kind !== "loaded") throw new Error("Expected a loaded graph");
  applyConfigDerivedState(opened.meta, null);
  const api = backend();
  vi.spyOn(api, "getPage").mockImplementation(graph.getPage);
  // The calendar asks for the day, not for a name.
  const read = vi.spyOn(api, "journalDay").mockImplementation(graph.journalDay);
  vi.spyOn(api, "getPageByPath").mockImplementation(graph.getPageByPath);
  vi.spyOn(api, "journalContentDays").mockImplementation(graph.journalContentDays);
  vi.spyOn(api, "onPageMail").mockImplementation(graph.onPageMail);
  vi.spyOn(api, "pageWindowReloaded").mockImplementation(graph.pageWindowReloaded);
  vi.spyOn(api, "pageOpen").mockImplementation(graph.pageOpen);
  vi.spyOn(api, "pageClose").mockImplementation(graph.pageClose);
  vi.spyOn(api, "pageWait").mockImplementation(graph.pageWait);
  const submit = vi.spyOn(api, "pageSubmit").mockImplementation(graph.pageSubmit);
  await bindHost();
  const snapshot = () => Promise.all([graph.getPageByPath(third), graph.getPageByPath(ninth), graph.pageInventory()]);
  const before = await snapshot();
  resetTabsToJournals();
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <><CalendarJump /><PageView /></>, root);
  const calendar = () => root.querySelector<HTMLButtonElement>('button[title="Go to date"]')!;
  const day = (number: string) => [...document.querySelectorAll<HTMLButtonElement>(".dp-cell")]
    .find(button => button.textContent === number)!;
  const readsVisible = () => vi.waitFor(async () => {
    const route = current().route();
    const page = (await read.mock.results.at(-1)?.value)?.page;
    expect(page?.name).toBe(route.kind === "page" ? route.name : null);
    expect(page?.blocks[0]?.raw).toBeTruthy();
    expect(document.body.textContent).toContain(page!.blocks[0].raw);
  });
  try {
    calendar().click();
    document.querySelector<HTMLButtonElement>(".dp-today")!.click();
    await readsVisible();
    const todayRead = (await read.mock.results.at(-1)?.value)?.page;
    expect.soft(todayRead?.id).toBe(ninth);
    expect(await snapshot()).toEqual(before);
    expect(submit).not.toHaveBeenCalled();

    calendar().click();
    day("3").click();
    await vi.waitFor(() => expect(document.body.textContent).toContain("November 3 entry"));
    calendar().click();
    day("9").click();
    await readsVisible();
    expect.soft(document.body.textContent).toContain("November 9 entry");
    expect(await snapshot()).toEqual(before);
    expect(submit).not.toHaveBeenCalled();
    root.querySelector<HTMLButtonElement>(".page-trailing-block-target")!.click();
    const editor = await vi.waitFor(() => {
      const active = maybeEditorIn(root);
      expect(active).not.toBeNull();
      return active!;
    });
    editor.input("Typed in the calendar's November 9 journal");
    editor.element.blur();
    const route = current().route();
    if (route.kind !== "page") throw new Error("Expected a journal route");
    expect(await flushPage(route.name)).toBe(true);
    expect(submit.mock.calls.map(([, , path]) => path)).toEqual([ninth]);
    expect(await graph.getPageByPath(third)).toEqual(before[0]);
    expect((await graph.getPageByPath(ninth))?.blocks.map(block => block.raw)).toEqual([
      "November 9 entry", "Typed in the calendar's November 9 journal",
    ]);
  } finally {
    dispose();
    resetTabsToJournals();
    resetStore();
    setGraphMeta(null);
    setJournalFormats(GRAPH_CONFIG_DEFAULTS.journal_page_title_format, GRAPH_CONFIG_DEFAULTS.journal_file_name_format);
    setToasts([]);
  }
});

describe("CalendarJump transient ownership", () => {
  it.each(["day", "today", "trigger"])("GH #740: Shift-click %s opens the journal in the sidebar and leaves the route alone", async (target) => {
    mainPaneRouter.openPageTarget(fromRow({ name: "Calendar host", pageKind: "page" }));
    const before = current().route();
    const { root, dispose } = mountCalendar();
    try {
      const trigger = root.querySelector<HTMLButtonElement>('button[title="Go to date"]')!;
      if (target !== "trigger") trigger.click();
      const button = target === "trigger" ? trigger : document.querySelector<HTMLButtonElement>(target === "today" ? ".dp-today" : ".dp-cell.today")!;
      button.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: true }));
      await vi.waitFor(() => expect(rightSidebar()).toContainEqual(expect.objectContaining({ kind: "page", name: journalTitle(journalClock.now()), pageKind: "journal" })));
      expect(current().route()).toEqual(before);
      expect(document.querySelector(".calendar-jump-pop")).toBeNull();
    } finally { dispose(); }
  });
  it("keeps calendar dots on unrelated saves and reloads journal edits, full and gaps", async () => {
    bumpGraphEpoch();
    let rev = 0;
    const publish = (journals = false, full = false) => {
      applyChangeSummary({ rev: String(++rev), pages: [], blocks: [], linksTo: [], props: {}, inventoryChanged: false, full, journals });
      flushChangeKeys(true);
    };
    publish();
    const mounted = mountCalendar();
    const days = vi.mocked(backend().journalContentDays);
    try {
      mounted.root.querySelector<HTMLButtonElement>('button[title="Go to date"]')!.click();
      await vi.waitFor(() => expect(days).toHaveBeenCalledTimes(1));
      publish();
      await Promise.resolve();
      expect(days).toHaveBeenCalledTimes(1);
      publish(true);
      await vi.waitFor(() => expect(days).toHaveBeenCalledTimes(2));
      publish(false, true);
      await vi.waitFor(() => expect(days).toHaveBeenCalledTimes(3));
      rev += 2; publish();
      await vi.waitFor(() => expect(days).toHaveBeenCalledTimes(4));
    } finally { mounted.dispose(); }
  });
  it("drops old graph journal dots while the calendar stays open", async () => {
    let resolveOld!: (days: number[]) => void;
    const days = vi.spyOn(backend(), "journalContentDays")
      .mockImplementationOnce(() => new Promise((resolve) => { resolveOld = resolve; }))
      .mockResolvedValue([]);
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <CalendarJump />, root);
    try {
      root.querySelector<HTMLButtonElement>('button[title="Go to date"]')!.click();
      await vi.waitFor(() => expect(days).toHaveBeenCalledTimes(1));
      bumpGraphEpoch();
      resolveOld([new Date().getFullYear() * 10000 + (new Date().getMonth() + 1) * 100 + 1]);
      await vi.waitFor(() => expect(days).toHaveBeenCalledTimes(2));
      expect(root.querySelectorAll(".dp-cell.has-content")).toHaveLength(0);
    } finally { dispose(); }
  });
  it("exposes the same date-picker opener for a compact toolbar parent", async () => {
    let openFromOverflow: (() => void) | undefined;
    const root = document.createElement("div");
    document.body.append(root);
    vi.spyOn(backend(), "journalContentDays").mockResolvedValue([]);
    const dispose = render(() => <CalendarJump onOpenReady={(open) => { openFromOverflow = open; }} />, root);
    try {
      await vi.waitFor(() => expect(openFromOverflow).toBeTypeOf("function"));
      openFromOverflow!();
      await vi.waitFor(() => expect(document.querySelector(".calendar-jump-pop")).not.toBeNull());
    } finally {
      dispose();
    }
  });

  it.each(["escape", "back"] as const)("owns one %s rung and restores its real trigger", async (reason) => {
    const lower = lowerSentinel(`calendar-lower-${reason}`);
    const { root, dispose } = mountCalendar();
    try {
      const trigger = root.querySelector<HTMLButtonElement>('button[title="Go to date"]')!;
      trigger.click();
      await vi.waitFor(() => expect(document.querySelector(".calendar-jump-pop")).not.toBeNull());

      expect(dismissTopTransient(reason)).toBe(true);
      await vi.waitFor(() => expect(document.querySelector(".calendar-jump-pop")).toBeNull());
      expect(lower.dismissals()).toBe(0);
      expect(document.activeElement).toBe(trigger);

      expect(dismissTopTransient(reason)).toBe(true);
      expect(lower.dismissals()).toBe(1);
    } finally {
      lower.unregister();
      dispose();
    }
  });

  it("unregisters after backdrop close and component disposal", async () => {
    const lower = lowerSentinel("calendar-cleanup-lower");
    const first = mountCalendar();
    const trigger = first.root.querySelector<HTMLButtonElement>('button[title="Go to date"]')!;
    trigger.click();
    await vi.waitFor(() => expect(document.querySelector(".calendar-jump-pop")).not.toBeNull());
    document.body.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, clientX: 500 }));
    await vi.waitFor(() => expect(document.querySelector(".calendar-jump-pop")).toBeNull());
    expect(dismissTopTransient("escape")).toBe(true);
    expect(lower.dismissals()).toBe(1);

    trigger.click();
    await vi.waitFor(() => expect(document.querySelector(".calendar-jump-pop")).not.toBeNull());
    first.dispose();
    expect(dismissTopTransient("back")).toBe(true);
    expect(lower.dismissals()).toBe(2);
    lower.unregister();
  });

  it("keeps two mounted calendars as independent owners", async () => {
    const lower = lowerSentinel("calendar-instances-lower");
    const { root, dispose } = mountCalendar(2);
    try {
      const triggers = Array.from(root.querySelectorAll<HTMLButtonElement>('button[title="Go to date"]'));
      triggers[0].click();
      triggers[1].click();
      await vi.waitFor(() => expect(document.querySelectorAll(".calendar-jump-pop")).toHaveLength(2));

      expect(dismissTopTransient("escape")).toBe(true);
      await vi.waitFor(() => expect(document.querySelectorAll(".calendar-jump-pop")).toHaveLength(1));
      expect(lower.dismissals()).toBe(0);
      expect(document.activeElement).toBe(triggers[1]);

      expect(dismissTopTransient("back")).toBe(true);
      await vi.waitFor(() => expect(document.querySelectorAll(".calendar-jump-pop")).toHaveLength(0));
      expect(lower.dismissals()).toBe(0);
      expect(document.activeElement).toBe(triggers[1]); // the focus had left the box: it stays where it is

      expect(dismissTopTransient("escape")).toBe(true);
      expect(lower.dismissals()).toBe(1);
    } finally {
      lower.unregister();
      dispose();
    }
  });
});
