import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { applyChangeSummary } from "./changeSummary";
import { changed, changedAny, flushChangeKeys, fullChangeKeyFlushCount, installOwnPublication, noteOwnPublication, observeReleases, releaseOutsideChange, setRefreshEverything } from "./changeKeys";
import { bumpGraphEpoch } from "./graphSession";
import { invalidateBinding } from "./binding";
import { resetRefreshReads, trackRefreshRead } from "./interface/refreshReads";
import type { ChangeSummary } from "./changeSummary";

let rev = 0;
function stage(fields: Partial<ChangeSummary> = {}) {
  applyChangeSummary({ rev: String(++rev), full: false, pages: [], blocks: [], linksTo: [], textTo: [], tagsTo: [], tagTableTo: [], refsTo: [], props: {}, inventoryChanged: false, ...fields });
}
beforeEach(() => {
  bumpGraphEpoch(); rev = 0; stage(); flushChangeKeys(true);
});
afterEach(() => {
  setRefreshEverything(false); installOwnPublication(() => null, () => {});
  resetRefreshReads(); vi.useRealTimers();
});

it("GH #886: counts full fallback flushes without changing precise or fallback invalidation", () => {
  const before = fullChangeKeyFlushCount();
  const original = changed("future:counter");
  stage({ days: false, journals: false, templates: false }); flushChangeKeys(true);
  expect(fullChangeKeyFlushCount()).toBe(before);
  expect(changed("future:counter")).toBe(original);
  flushChangeKeys();
  flushChangeKeys(true); // A promised but absent summary is still a full flush.
  stage({ full: true }); flushChangeKeys(true);
  rev += 2; stage(); flushChangeKeys(true); // Gap in host summary evidence.
  expect(fullChangeKeyFlushCount()).toBe(before + 4);
  expect(changed("future:counter")).not.toBe(original);
  bumpGraphEpoch(); stage(); flushChangeKeys(true); // First summary in a new graph.
  expect(fullChangeKeyFlushCount()).toBe(before + 5);
});

it("precise day, journal-content and template evidence fires only its reader family", () => {
  const names = ["days", "journals", "templates", "publication"];
  const before = names.map(changed);
  const fullBefore = fullChangeKeyFlushCount();
  stage({ days: false, journals: false, templates: false }); flushChangeKeys(true);
  expect(names.slice(0, 3).map(changed)).toEqual(before.slice(0, 3));
  expect(changed("publication")).not.toBe(before[3]);
  expect(fullChangeKeyFlushCount()).toBe(fullBefore);
  for (const field of ["days", "journals", "templates"] as const) {
    const previous = names.map(changed);
    stage({ days: false, journals: false, templates: false, [field]: true }); flushChangeKeys(true);
    names.slice(0, 3).forEach((name, i) => name === field
      ? expect(changed(name)).not.toBe(previous[i]) : expect(changed(name)).toBe(previous[i]));
  }
  stage({ full: true }); flushChangeKeys(true);
  expect(fullChangeKeyFlushCount()).toBe(fullBefore + 1);
});

it("stages and unions exact keys until the publication gate drains them", () => {
  const before = [changed("block:a"), changed("block:b"), changed("page:p"), changed("icon:p"), changed("other:x")];
  stage({ blocks: ["a"], pages: ["p"] });
  stage({ blocks: ["b"], props: { p: ["icon"] } });
  expect([changed("block:a"), changed("page:p"), changed("icon:p")]).toEqual([before[0], before[2], before[3]]);
  flushChangeKeys(true);
  for (const [i, key] of ["block:a", "block:b", "page:p", "icon:p"].entries()) expect(changed(key)).not.toBe(before[i]);
  expect(changed("other:x")).toBe(before[4]);
});

it("an outside change asks for answers from its own pages, not from pages whose own saves are still staged", () => {
  const asked: string[][] = [];
  const stop = observeReleases({ outside: pages => { asked.push([...pages]); return []; } });
  try {
    const before = changed("page:own1");
    for (const name of ["own1", "own2", "foreign"]) stage({ pages: [name] });
    releaseOutsideChange(["foreign"]);
    expect(asked).toEqual([["foreign"]]);
    expect(changed("page:own1")).not.toBe(before);
  } finally { stop(); }
});

it.each(["full", "gap", "epoch", "binding", "no summary", "missing expected summary", "debug"])("%s fires every key, including unknown kinds", reason => {
  const keys = ["block:other", "page:other", "icon:other", "text:other", "tags:other", "tagTable:other", "refsTo:other", "future:other"];
  const before = keys.map(changed);
  if (reason === "epoch") bumpGraphEpoch();
  else if (reason === "binding") invalidateBinding();
  else if (reason === "no summary") flushChangeKeys();
  else if (reason === "missing expected summary") flushChangeKeys(true);
  else {
    if (reason === "gap") rev += 2;
    if (reason === "debug") setRefreshEverything(true);
    stage({ full: reason === "full" }); flushChangeKeys(true);
  }
  keys.forEach((key, i) => expect(changed(key)).not.toBe(before[i]));
});

it("S2 target keys stage precisely and legacy summaries refresh just the missing families", () => {
  const keys = ["text:p", "tags:p", "refsTo:id", "links:p", "text:other", "block:other"];
  const before = keys.map(changed);
  stage({ textTo: ["p"], tagsTo: ["p"], refsTo: ["id"], linksTo: ["p"] });
  expect(keys.map(changed)).toEqual(before);
  flushChangeKeys(true);
  keys.forEach((key, i) => i < 4 ? expect(changed(key)).not.toBe(before[i]) : expect(changed(key)).toBe(before[i]));
  const precise = keys.map(changed);
  stage({ textTo: undefined, tagsTo: undefined, refsTo: undefined }); flushChangeKeys(true);
  keys.forEach((key, i) => [0, 1, 2, 4].includes(i) ? expect(changed(key)).not.toBe(precise[i]) : expect(changed(key)).toBe(precise[i]));
});

it("shown members join without another initial read and update the combined token", () => {
  const initial = changedAny(["links:p"]);
  expect(changedAny(["links:p", "block:shown"])).toBe(initial);
  stage({ blocks: ["unrelated"] }); flushChangeKeys(true);
  expect(changedAny(["links:p", "block:shown"])).toBe(initial);
  stage({ blocks: ["shown"] }); flushChangeKeys(true);
  expect(changedAny(["links:p", "block:shown"])).not.toBe(initial);
});

it("registered query keys fire only for affected subscriptions", () => {
  const before = [changed("query:narrow"), changed("query:links"), changed("query:unrelated")];
  stage({ queryTo: ["narrow", "links"] } as Partial<ChangeSummary>);
  flushChangeKeys(true);
  expect(changed("query:narrow")).not.toBe(before[0]);
  expect(changed("query:links")).not.toBe(before[1]);
  expect(changed("query:unrelated")).toBe(before[2]);
});

it("older hosts without S5 hints refresh all three families conservatively", () => {
  const names = ["days", "journals", "templates"];
  const before = names.map(changed);
  stage(); flushChangeKeys(true);
  names.forEach((name, i) => expect(changed(name)).not.toBe(before[i]));
});

it("a summary-only delivery waits for the trailing delay and the previous refresh reads", async () => {
  vi.useFakeTimers();
  const before = changed("block:a");
  let finish!: () => void;
  trackRefreshRead(new Promise<void>(resolve => { finish = resolve; }));
  stage({ blocks: ["a"] });
  await vi.advanceTimersByTimeAsync(700);
  expect(changed("block:a")).toBe(before);
  finish(); await vi.advanceTimersByTimeAsync(0);
  expect(changed("block:a")).not.toBe(before);
});

it("summary-only refreshes have a bounded hold and are retired with their graph", async () => {
  vi.useFakeTimers();
  trackRefreshRead(new Promise<void>(() => {}));
  const before = changed("block:a");
  stage({ blocks: ["a"] });
  await vi.advanceTimersByTimeAsync(5699);
  expect(changed("block:a")).toBe(before);
  await vi.advanceTimersByTimeAsync(1);
  expect(changed("block:a")).not.toBe(before);
  stage({ blocks: ["a"] }); bumpGraphEpoch();
  const replacement = changed("block:a");
  await vi.advanceTimersByTimeAsync(6000);
  expect(changed("block:a")).toBe(replacement);
});

it("a local host publication retains its existing wait/hold ownership", async () => {
  vi.useFakeTimers();
  let answer!: () => void;
  installOwnPublication(() => ({ wait: new Promise<void>((resolve) => { answer = resolve; }), current: () => false }), () => {});
  noteOwnPublication();
  const before = changed("block:a");
  stage({ blocks: ["a"] });
  await vi.advanceTimersByTimeAsync(6000);
  expect(changed("block:a")).toBe(before);
  flushChangeKeys(true);
  expect(changed("block:a")).not.toBe(before);
  answer();
});
