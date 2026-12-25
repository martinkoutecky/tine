// Typed text that is not in its file after a minute is named, whatever the
// reason (GH #1146): the page list the "not saved" sign shows.

import { createRoot } from "solid-js";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { backend } from "../../interface/backend";
import { resetStore, setRaw } from "../index";
import { loadRoutedPage, pinPageWhileDrafting } from "../workingSet";
import { flushPage, resolveConflict, watchUnwritten } from "./wiring";
import { bindTestHost, mailPage, type TestHost } from "./wiring.test.support";

const PATH = "pages/Notes.md";
let unwrittenPages: ReturnType<typeof watchUnwritten>;
const names = () => unwrittenPages().map((page) => page.name);
const page = (rev = "r1") => ({ name: "Notes", kind: "page" as const, title: "Notes", id: PATH, rev, pre_block: null,
  blocks: [{ id: "notes-block", raw: "before", collapsed: false, children: [] }] });
let stop = () => {};
let host: TestHost;

beforeEach(async () => {
  resetStore();
  loadRoutedPage(page());
  host = await bindTestHost();
});

/** The host holds the page for this window and its first text is in the file
 * (in real time: the mock host parses), then time is the test's. */
async function start(held = true) {
  if (held) {
    type("warm");
    expect(await flushPage("Notes")).toBe(true);
  }
  vi.useFakeTimers();
  createRoot((dispose) => { unwrittenPages = watchUnwritten(); stop = dispose; });
}
afterEach(() => { stop(); vi.useRealTimers(); resetStore(); vi.restoreAllMocks(); });

const type = (raw: string) => setRaw("notes-block", raw, { timetracking: false });
const wait = (ms: number) => vi.advanceTimersByTimeAsync(ms);
const never = () => new Promise<never>(() => {});

/** Typed, a minute and a bit later: named, with the time of the typing. */
async function expectNamedAfterAMinute() {
  const at = Date.now();
  type("typed");
  await wait(55_000);
  expect(names()).toEqual([]);
  await wait(15_000);
  expect(names()).toEqual(["Notes"]);
  expect(Math.abs(unwrittenPages()[0].since! - at)).toBeLessThan(1000);
}

it("says nothing when the text reaches the file", async () => {
  await start();
  type("typed");
  await wait(5 * 60_000);
  expect(names()).toEqual([]);
});

it("says nothing while typing goes on without a pause and saves go through", async () => {
  await start();
  for (let i = 0; i < 400; i += 1) {
    type(`typed ${i}`);
    await wait(500);
    expect(names()).toEqual([]);
  }
});

it("names a page whose send is never answered", async () => {
  await start();
  vi.spyOn(backend(), "pageSubmit").mockImplementation(never);
  await expectNamedAfterAMinute();
});

it("names a page whose open is never answered", async () => {
  vi.spyOn(backend(), "pageOpen").mockImplementation(never);
  await start(false);
  await expectNamedAfterAMinute();
});

it("names a page the host refused silently", async () => {
  await start();
  vi.spyOn(backend(), "pageSubmit").mockResolvedValue({ reason: "not-admitted" });
  await expectNamedAfterAMinute();
});

it("names a page whose disk step never returns, and drops the name once it does", async () => {
  await start();
  let release!: () => void;
  const stuck = new Promise<void>((resolve) => { release = resolve; });
  const real = backend().pageWait.bind(backend());
  vi.spyOn(backend(), "pageWait").mockImplementation(async (...args) => { await stuck; return real(...args); });
  await expectNamedAfterAMinute();
  release();
  await wait(10_000);
  expect(names()).toEqual([]);
});

it("says nothing on a slow disk that finishes within the minute", async () => {
  await start();
  const real = backend().pageWait.bind(backend());
  vi.spyOn(backend(), "pageWait").mockImplementation(async (...args) => {
    await new Promise((resolve) => setTimeout(resolve, 10_000));
    return real(...args);
  });
  type("typed");
  for (let second = 0; second < 180; second += 1) { await wait(1000); expect(names()).toEqual([]); }
});

it("names a page in conflict until the file takes the text, and not after Use disk", async () => {
  await start();
  vi.spyOn(backend(), "pageWait").mockResolvedValue({ refused: [PATH] });
  await expectNamedAfterAMinute();
  host.deliver({ key: PATH, answer: null, page: mailPage(9, page("r2"), { conflict: true }) });
  await wait(60_000);
  expect(names()).toEqual(["Notes"]);
  const discard = resolveConflict("Notes", "disk");
  await wait(1000);
  await discard;
  await wait(10_000);
  expect(names()).toEqual([]);
});

// REG-TYPED-TEXT-ALWAYS-TAKEN: the sign follows the text, not its page.
it("names a text only the running Tine has until it is on the disk, whatever its page does", async () => {
  await start();
  let memory = true;
  vi.spyOn(backend(), "pageKept").mockImplementation(async () =>
    ({ texts: [{ id: "a1", page: PATH, text: "- early\n", memory }], unreadable: [] }));
  host.deliver({ key: PATH, answer: null, page: mailPage(9, page("r2")), notice: { setAside: "a1" } });
  await wait(55_000);
  expect(names()).toEqual([]);
  await wait(15_000);
  expect(names()).toEqual(["Notes"]);
  // The page's own text is saved: the other one still is not.
  type("typed");
  expect(await Promise.all([flushPage("Notes"), wait(5_000)])).toEqual([true, expect.anything()]);
  await wait(10_000);
  expect(names()).toEqual(["Notes"]);
  memory = false;
  await wait(10_000);
  expect(names()).toEqual([]);
});

it("does not count the time the computer slept", async () => {
  await start();
  vi.spyOn(backend(), "pageSubmit").mockImplementation(never);
  type("typed");
  await wait(5_000);
  vi.setSystemTime(Date.now() + 3_600_000);
  await wait(30_000);
  expect(names()).toEqual([]);
  await wait(40_000);
  expect(names()).toEqual(["Notes"]);
});

it("says nothing about a page that is only read", async () => {
  await start();
  await wait(5 * 60_000);
  expect(names()).toEqual([]);
});

it("does not give a draft the age of an earlier draft on the same page", async () => {
  await start();
  // Cell after cell, each committed before the next: every check meets one.
  let draft = {};
  const unpin = pinPageWhileDrafting(() => null, () => ({ page: "Notes", text: "12", parts: [draft] }));
  for (let cell = 0; cell < 24; cell += 1) {
    draft = {};
    await wait(5_000);
    expect(names()).toEqual([]);
  }
  await wait(70_000);
  expect(names()).toEqual(["Notes"]);
  unpin();
});

it("keeps the oldest age of a draft made of several parts", async () => {
  await start();
  const first = {}, second = {};
  let parts: object[] = [first, second];
  const at = Date.now();
  const unpin = pinPageWhileDrafting(() => null, () => ({ page: "Notes", text: "a", parts }));
  await wait(70_000);
  parts = [second];
  await wait(5_000);
  expect(Math.abs(unwrittenPages()[0].since! - at)).toBeLessThan(6_000);
  unpin();
});
