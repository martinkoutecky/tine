import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../backend";
import {
  clearTransientLayersForTest,
  dismissTopTransient,
  registerTransientLayer,
} from "../transientLayers";
import { CalendarJump } from "./CalendarJump";
import { bumpGraphEpoch, bumpDataRev } from "../graphSession";
import { applyChangeSummary } from "../changeSummary";
import { applySidebarSession, rightSidebar } from "../ui";
import { mainPaneRouter } from "../navigation/router";
import { appNow, journalTitle, localDayKey } from "../journal";
import { resetStore } from "../document";
import { current } from "../navigation";

afterEach(() => {
  resetStore();
  applySidebarSession({ right: false, items: [] });
  clearTransientLayersForTest();
  vi.restoreAllMocks();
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

describe("CalendarJump transient ownership", () => {
  it.each(["day", "today", "trigger"])("GH #740: Shift-click %s opens the journal in the sidebar and leaves the route alone", async (target) => {
    const now = appNow(), day = localDayKey(now), name = journalTitle(now), path = "journals/calendar-today.md";
    const readDay = vi.spyOn(backend(), "journalDay").mockResolvedValue({ page: { name, title: name, id: path, day,
      kind: "journal", rev: "disk", pre_block: null, blocks: [] }, journal: { day, proposed: false, unreadable: null } });
    mainPaneRouter.openPageTarget({ name: "Calendar host", pageKind: "page" });
    const before = current().route();
    const { root, dispose } = mountCalendar();
    try {
      const trigger = root.querySelector<HTMLButtonElement>('button[title="Go to date"]')!;
      if (target !== "trigger") trigger.click();
      const button = target === "trigger" ? trigger : root.querySelector<HTMLButtonElement>(target === "today" ? ".dp-today" : ".dp-cell.today")!;
      button.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: true }));
      await vi.waitFor(() => expect(rightSidebar()).toContainEqual(expect.objectContaining({ kind: "page", name, pageKind: "journal", day, path })));
      expect(readDay.mock.calls).toEqual([[day]]);
      expect(current().route()).toEqual(before);
      expect(root.querySelector(".calendar-jump-pop")).toBeNull();
    } finally { dispose(); }
  });
  it("keeps calendar dots on unrelated saves and reloads journal edits, full and gaps", async () => {
    bumpGraphEpoch();
    let rev = 0;
    const publish = (journals = false, full = false) => {
      applyChangeSummary({ rev: String(++rev), pages: [], blocks: [], linksTo: [], props: {}, inventoryChanged: false, full, journals });
      bumpDataRev(true);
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
      await vi.waitFor(() => expect(root.querySelector(".calendar-jump-pop")).not.toBeNull());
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
      await vi.waitFor(() => expect(root.querySelector(".calendar-jump-pop")).not.toBeNull());

      expect(dismissTopTransient(reason)).toBe(true);
      await vi.waitFor(() => expect(root.querySelector(".calendar-jump-pop")).toBeNull());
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
    await vi.waitFor(() => expect(first.root.querySelector(".dp-overlay")).not.toBeNull());
    first.root.querySelector<HTMLElement>(".dp-overlay")!.click();
    await vi.waitFor(() => expect(first.root.querySelector(".calendar-jump-pop")).toBeNull());
    expect(dismissTopTransient("escape")).toBe(true);
    expect(lower.dismissals()).toBe(1);

    trigger.click();
    await vi.waitFor(() => expect(first.root.querySelector(".calendar-jump-pop")).not.toBeNull());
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
      await vi.waitFor(() => expect(root.querySelectorAll(".calendar-jump-pop")).toHaveLength(2));

      expect(dismissTopTransient("escape")).toBe(true);
      await vi.waitFor(() => expect(root.querySelectorAll(".calendar-jump-pop")).toHaveLength(1));
      expect(lower.dismissals()).toBe(0);
      expect(document.activeElement).toBe(triggers[1]);

      expect(dismissTopTransient("back")).toBe(true);
      await vi.waitFor(() => expect(root.querySelectorAll(".calendar-jump-pop")).toHaveLength(0));
      expect(lower.dismissals()).toBe(0);
      expect(document.activeElement).toBe(triggers[0]);

      expect(dismissTopTransient("escape")).toBe(true);
      expect(lower.dismissals()).toBe(1);
    } finally {
      lower.unregister();
      dispose();
    }
  });
});
