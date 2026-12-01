import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { applyChangeSummary } from "./changeSummary";
import { changed, changedAny, flushChangeKeys, fullChangeKeyFlushCount, installOwnPublication, noteOwnPublication, setRefreshEverything } from "./changeKeys";
import { bumpDataRev, bumpGraphEpoch } from "./graphSession";
import { dataRev } from "./dataRevision";
import { invalidateBinding } from "./binding";
import { resetRefreshReads, trackRefreshRead } from "./refreshReads";
import type { ChangeSummary } from "./backendTypes";

let rev = 0;
function stage(fields: Partial<ChangeSummary> = {}) {
  applyChangeSummary({ rev: String(++rev), full: false, pages: [], blocks: [], linksTo: [], textTo: [], tagsTo: [], tagTableTo: [], refsTo: [], props: {}, inventoryChanged: false, ...fields });
}
beforeEach(() => {
  bumpGraphEpoch(); rev = 0; stage(); bumpDataRev(true);
});
afterEach(() => {
  setRefreshEverything(false); installOwnPublication(() => null, () => {});
  resetRefreshReads(); vi.useRealTimers();
});

it("GH #886: counts full fallback flushes without changing precise or fallback invalidation", () => {
  const before = fullChangeKeyFlushCount();
  const original = changed("future:counter");
  stage({ days: false, journals: false, templates: false }); bumpDataRev(true);
  expect(fullChangeKeyFlushCount()).toBe(before);
  expect(changed("future:counter")).toBe(original);
  bumpDataRev();
  bumpDataRev(true); // A promised but absent summary is still a full flush.
  stage({ full: true }); bumpDataRev(true);
  rev += 2; stage(); bumpDataRev(true); // Gap in host summary evidence.
  expect(fullChangeKeyFlushCount()).toBe(before + 4);
  expect(changed("future:counter")).not.toBe(original);
  bumpGraphEpoch(); stage(); bumpDataRev(true); // First summary in a new graph.
  expect(fullChangeKeyFlushCount()).toBe(before + 5);
});

it("precise day, journal-content and template evidence fires only its reader family; dataRev is full-only", () => {
  const names = ["days", "journals", "templates", "publication"];
  const before = names.map(changed);
  const fullBefore = dataRev();
  stage({ days: false, journals: false, templates: false }); bumpDataRev(true);
  expect(names.slice(0, 3).map(changed)).toEqual(before.slice(0, 3));
  expect(changed("publication")).not.toBe(before[3]);
  expect(dataRev()).toBe(fullBefore);
  for (const field of ["days", "journals", "templates"] as const) {
    const previous = names.map(changed);
    stage({ days: false, journals: false, templates: false, [field]: true }); bumpDataRev(true);
    names.slice(0, 3).forEach((name, i) => name === field
      ? expect(changed(name)).not.toBe(previous[i]) : expect(changed(name)).toBe(previous[i]));
  }
  stage({ full: true }); bumpDataRev(true);
  expect(dataRev()).toBeGreaterThan(fullBefore);
});

it("stages and unions exact keys until the publication gate drains them", () => {
  const before = [changed("block:a"), changed("block:b"), changed("page:p"), changed("icon:p"), changed("other:x")];
  stage({ blocks: ["a"], pages: ["p"] });
  stage({ blocks: ["b"], props: { p: ["icon"] } });
  expect([changed("block:a"), changed("page:p"), changed("icon:p")]).toEqual([before[0], before[2], before[3]]);
  bumpDataRev(true);
  for (const [i, key] of ["block:a", "block:b", "page:p", "icon:p"].entries()) expect(changed(key)).not.toBe(before[i]);
  expect(changed("other:x")).toBe(before[4]);
});

it.each(["full", "gap", "epoch", "binding", "no summary", "missing expected summary", "debug"])("%s fires every key, including unknown kinds", reason => {
  const keys = ["block:other", "page:other", "icon:other", "text:other", "tags:other", "tagTable:other", "refsTo:other", "future:other"];
  const before = keys.map(changed);
  if (reason === "epoch") bumpGraphEpoch();
  else if (reason === "binding") invalidateBinding();
  else if (reason === "no summary") bumpDataRev();
  else if (reason === "missing expected summary") bumpDataRev(true);
  else {
    if (reason === "gap") rev += 2;
    if (reason === "debug") setRefreshEverything(true);
    stage({ full: reason === "full" }); bumpDataRev(true);
  }
  keys.forEach((key, i) => expect(changed(key)).not.toBe(before[i]));
});

it("S2 target keys stage precisely and legacy summaries refresh just the missing families", () => {
  const keys = ["text:p", "tags:p", "refsTo:id", "links:p", "text:other", "block:other"];
  const before = keys.map(changed);
  stage({ textTo: ["p"], tagsTo: ["p"], refsTo: ["id"], linksTo: ["p"] });
  expect(keys.map(changed)).toEqual(before);
  bumpDataRev(true);
  keys.forEach((key, i) => i < 4 ? expect(changed(key)).not.toBe(before[i]) : expect(changed(key)).toBe(before[i]));
  const precise = keys.map(changed);
  stage({ textTo: undefined, tagsTo: undefined, refsTo: undefined }); bumpDataRev(true);
  keys.forEach((key, i) => [0, 1, 2, 4].includes(i) ? expect(changed(key)).not.toBe(precise[i]) : expect(changed(key)).toBe(precise[i]));
});

it("shown members join without another initial read and update the combined token", () => {
  const initial = changedAny(["links:p"]);
  expect(changedAny(["links:p", "block:shown"])).toBe(initial);
  stage({ blocks: ["unrelated"] }); bumpDataRev(true);
  expect(changedAny(["links:p", "block:shown"])).toBe(initial);
  stage({ blocks: ["shown"] }); bumpDataRev(true);
  expect(changedAny(["links:p", "block:shown"])).not.toBe(initial);
});

it("registered query keys fire only for affected subscriptions", () => {
  const before = [changed("query:narrow"), changed("query:links"), changed("query:unrelated")];
  stage({ queryTo: ["narrow", "links"] } as Partial<ChangeSummary>);
  bumpDataRev(true);
  expect(changed("query:narrow")).not.toBe(before[0]);
  expect(changed("query:links")).not.toBe(before[1]);
  expect(changed("query:unrelated")).toBe(before[2]);
});

it("older hosts without S5 hints refresh all three families conservatively", () => {
  const names = ["days", "journals", "templates"];
  const before = names.map(changed);
  stage(); bumpDataRev(true);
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
