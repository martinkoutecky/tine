import { batch, createMemo, createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { invalidateBinding } from "./binding";
import { answerCurrent, flushChangeKeys, releaseOutsideChange } from "./changeKeys";
import { applyChangeSummary, setChangeSummaryBaseline } from "./changeSummary";
import { createCollapsedRevision } from "./actions/collapsedRevision";
import { endEdit, startEditing } from "./document/editorController";
import { bumpGraphEpoch, graphEpoch } from "./graphSession";
import { createAnswerDay, journalClock, setCurrentDayKeyForTest } from "./journal";
import { resetSharedQueryResultsForTests, sharedQueryResult } from "./query/queryResultCache";
import { createQuerySubscription } from "./query/querySubscription";
import { createMembershipResource } from "./query/resultMembership";
import type { Served } from "./types";

type Snapshot = { text: string; day?: number };
const HOST_DAY = 20301010;
const TOMORROW = 20301011;
const end: (() => void)[] = [];
let initialDay: number;

beforeEach(() => {
  vi.useFakeTimers();
  initialDay = journalClock.shown();
  setCurrentDayKeyForTest(HOST_DAY);
  invalidateBinding();
  bumpGraphEpoch();
  setChangeSummaryBaseline("1");
});
afterEach(() => {
  end.splice(0).reverse().forEach(dispose => dispose());
  endEdit("blur");
  setCurrentDayKeyForTest(initialDay);
  vi.restoreAllMocks();
  vi.useRealTimers();
  resetSharedQueryResultsForTests();
});

const settle = () => vi.advanceTimersByTimeAsync(0);

function harness(relative = false) {
  let rev = 1n, text = "original", root = "A";
  const active = new Set<string>();
  let held: { id: string | undefined; promise: Promise<void> } | undefined;
  const host = backend(), original = host.registerQuerySubscription;
  host.registerQuerySubscription = vi.fn<NonNullable<typeof original>>(async (id, request) => {
    if (request) {
      active.add(id);
      if (request.kind === "query") expect(request.context?.day).toEqual(expect.any(Number));
      if (held?.id === id) await held.promise;
    } else active.delete(id);
    return { mode: "narrow", rev: String(rev) };
  });
  end.push(() => { host.registerQuerySubscription = original; });
  function served(day: number): Served<Snapshot> {
    return { rev: String(rev), answer: { text, day: relative ? day : undefined } };
  }
  const run = vi.fn(async (day: number) => served(day));
  function pause() {
    let resolve!: (value: Served<Snapshot>) => void;
    run.mockImplementationOnce(() => new Promise(done => { resolve = done; }));
    return (at: Served<Snapshot> = served(HOST_DAY)) => resolve(at);
  }
  const change = (newText?: string) => {
    rev++;
    if (newText !== undefined) text = newText;
    const change = { rev: String(rev), pages: [], blocks: [], linksTo: [], props: {}, inventoryChanged: false,
      full: false, queryTo: newText === undefined ? [] : [...active] };
    return () => applyChangeSummary(change);
  };
  function bind(next: string, revision: bigint, value: string) {
    root = next; rev = revision; text = value;
    batch(() => {
      invalidateBinding();
      bumpGraphEpoch();
      setChangeSummaryBaseline(String(rev));
    });
  }
  function pauseRenewal() {
    let release!: () => void;
    held = { id: active.values().next().value, promise: new Promise(done => { release = done; }) };
    const resume = () => { held = undefined; release(); };
    end.push(resume);
    return resume;
  }
  function mount(folded = false) {
    return createRoot(dispose => {
      end.push(dispose);
      const [collapsed, setCollapsed] = createSignal(folded);
      const answerDay = createAnswerDay();
      const key = createMemo(() => `question:\0${answerDay.day()}`);
      const subscription = createQuerySubscription(() => ({
        kind: "query", query: { anchor: "block", filter: { kind: "true" }, source: { kind: "tql", original: "" } },
        context: { day: answerDay.day() },
      }), answerDay.day, () => [key()]);
      const freshness = createCollapsedRevision(subscription.revision, collapsed, key);
      const [shown, , stamp] = createMembershipResource(key, () => "display", async question => {
        if (!await subscription.ready()) return undefined;
        const day = answerDay.day();
        return sharedQueryResult(`${root}\0${graphEpoch()}`, question, subscription.floor(), () => run(day));
      }, (value, id) => value.text === id, () => !collapsed(), true, freshness.revision, subscription);
      answerDay.follow(() => shown.latest?.day);
      return {
        answer: () => shown.latest, stamp,
        current: () => { const at = stamp(); return !!at && answerCurrent(at, subscription.due()); },
        stale: () => freshness.stale(stamp(), subscription.floor()),
        unfold: () => setCollapsed(false),
      };
    });
  }
  return { mount, run, served, pause, pauseRenewal, change, bind, release: () => flushChangeKeys(true) };
}

describe("served views at the window boundary", () => {
  it("lateMountTest", async () => {
    const h = harness();
    h.mount(); await settle();
    h.change("new");
    const land = h.pause(), second = h.mount();
    await settle();
    expect(h.run).toHaveBeenCalledTimes(2);
    expect(second.answer()).toBeUndefined();
    land(); await settle();
    expect(second.answer()?.text).toBe("new");
  });

  it("foldedStaleTest", async () => {
    const h = harness(), folded = h.mount(true);
    await settle();
    h.change("new")(); h.release(); await settle();
    expect(folded.answer()?.text).toBe("original");
    expect(folded.stale()).toBe(true);
    expect(h.run).toHaveBeenCalledTimes(1);
    folded.unfold(); await settle();
    expect(folded.answer()?.text).toBe("new");
    expect(folded.stale()).toBe(false);
    expect(folded.current()).toBe(true);
    expect(h.run).toHaveBeenCalledTimes(2);
  });

  it("a folded reply already served by the released view stays current when opened", async () => {
    const h = harness();
    const land = h.pause(), pane = h.mount(true);
    await settle();
    const deliver = h.change("new");
    land(); await settle();
    deliver(); h.release(); await settle();
    expect(pane.answer()?.text).toBe("new");
    expect(pane.stale()).toBe(false);
    pane.unfold(); await settle();
    expect(pane.current()).toBe(true);
    expect(h.run).toHaveBeenCalledTimes(1);
  });

  it("outsideWithRevTest", async () => {
    const h = harness(), pane = h.mount();
    await settle();
    h.change("new");
    const land = h.pause();
    releaseOutsideChange(false, "2"); await settle();
    expect(pane.current()).toBe(false);
    land(); await settle();
    expect(pane.current()).toBe(true);
    expect(pane.answer()?.text).toBe("new");
  });

  it("ownRereadAdoptsTest", async () => {
    const h = harness(), pane = h.mount();
    await settle();
    const previous = pane.answer();
    h.change("new")(); h.release(); await settle();
    expect(pane.answer()?.text).toBe("new");
    expect(pane.answer()).not.toBe(previous);
    expect(pane.current()).toBe(true);
    expect(h.run).toHaveBeenCalledTimes(2);
  });

  it("crossPaneAdoptsTest", async () => {
    const h = harness(), first = h.mount();
    await settle();
    const previous = first.answer();
    h.change("new")();
    const second = h.mount();
    await settle();
    expect(first.answer()).not.toBe(previous);
    expect(first.answer()).toBe(second.answer());
    expect(first.current()).toBe(true);
    expect(h.run).toHaveBeenCalledTimes(2);
  });

  it("heldTest", async () => {
    const h = harness(), pane = h.mount();
    await settle();
    const previous = pane.answer();
    const land = h.pause();
    h.change("new")(); h.release();
    await settle();
    startEditing("original");
    land(); await settle();
    expect(pane.answer()).toBe(previous);
    endEdit("blur"); await settle();
    expect(pane.answer()?.text).toBe("new");
  });

  it.each([
    ["pullCrossPaneNotCurrentTest", false, false, false],
    ["pullCrossPaneFromEntryTest", false, false, false],
    ["pullCrossPaneIrrelevantBetweenTest", true, false, false],
    ["pullSecondPaneKeepsRowsTest", false, true, true],
    ["pullSecondPaneIrrelevantBetweenTest", true, true, true],
    ["pullSummaryBeforeRerunTest", false, true, false],
  ] as const)("%s", async (name, intervening, unchanged, deliverFirst) => {
    const h = harness(), first = h.mount();
    await settle();
    const previous = first.answer();
    const deliver = h.change(unchanged ? undefined : "new");
    if (deliverFirst) { deliver(); h.release(); }
    const renew = h.pauseRenewal();
    const second = h.mount();
    await settle();
    expect(second.answer()?.text).toBe(unchanged ? "original" : "new");
    expect(first.answer()).toBe(previous);
    expect(first.current()).toBe(false);
    if (name === "pullCrossPaneNotCurrentTest") return;
    if (unchanged && !deliverFirst) { deliver(); h.release(); }
    if (intervening) {
      const publish = h.change();
      if (unchanged) { publish(); h.release(); }
    }
    renew(); await settle();
    if (unchanged) expect(first.answer()).toBe(previous);
    else expect(first.answer()).not.toBe(previous);
    expect(first.current()).toBe(true);
    expect(first.stamp()?.rev).toBe(intervening ? 3n : 2n);
    expect(h.run).toHaveBeenCalledTimes(intervening ? 3 : 2);
  });

  it("twoRestartsLateLandingTest", async () => {
    const h = harness();
    const landOld = h.pause(), pane = h.mount();
    await settle();
    const retired = h.served(HOST_DAY);
    h.bind("B", 3n, "second"); await settle();
    expect(pane.answer()?.text).toBe("second");
    h.bind("A", 0n, "reopened"); await settle();
    landOld(retired); await settle();
    expect(pane.stamp()?.rev).toBe(0n);
    expect(pane.answer()?.text).toBe("reopened");
    expect(pane.current()).toBe(true);
  });

  it("pullMidnightAdoptsTest", async () => {
    const h = harness(true), pane = h.mount();
    await settle();
    const previous = pane.answer();
    const land = h.pause();
    setCurrentDayKeyForTest(TOMORROW); await settle();
    expect(pane.answer()).toBe(previous);
    land(h.served(TOMORROW)); await settle();
    expect(pane.answer()?.day).toBe(TOMORROW);
    expect(pane.answer()).not.toBe(previous);
    expect(h.run.mock.calls).toEqual([[HOST_DAY], [TOMORROW]]);
  });

  it.each(["midnightLagSecondPaneTest", "pullMidnightLagTest"])("%s", async () => {
    const h = harness(true), first = h.mount();
    await settle();
    const previous = first.answer();
    h.change()(); h.release();
    const second = h.mount();
    await settle();
    expect(first.answer()).toBe(previous);
    expect(first.stamp()?.rev).toBe(2n);
    expect(second.answer()?.day).toBe(HOST_DAY);
    setCurrentDayKeyForTest(TOMORROW); await settle();
    expect(first.answer()?.day).toBe(TOMORROW);
    expect(first.answer()).toBe(second.answer());
    expect(h.run.mock.calls).toEqual([[HOST_DAY], [HOST_DAY], [TOMORROW]]);
  });
});
