// The one holder of typed text that is in no page yet, against a file store that can fail, answer late, or
// belong to two windows at once.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { setGraphMeta } from "./graphSession";
import { dropText, flushKeptTexts, keepText, loadKeptTexts, resetKeptTextsForTests, sentText, settle, unreadableTexts, waitingTexts, type KeptPlace } from "./keptText";
import { setToasts, toasts } from "./toasts";
import type { GraphMeta } from "./types";

const reply: KeptPlace = { kind: "reply", at: { page: "P", kind: "page", raw: "a comment" } };
const graph = (key: string) => setGraphMeta({ key, root: `/${key}` } as unknown as GraphMeta);
const files = async (of: string | null = "g") => (await backend().keptTexts(of)).texts.map(({ text }) => text).sort();
const shown = () => waitingTexts().map(({ text }) => text);
/** Tine ends without a word: only the files are left. */
const killed = () => resetKeptTextsForTests();
const full = () => vi.spyOn(backend(), "keepText").mockRejectedValue(new Error("no space left"));

beforeEach(() => { vi.useFakeTimers(); graph("g"); });
afterEach(async () => {
  vi.restoreAllMocks();
  for (const of of ["g", "other", null]) for (const { id, text } of (await backend().keptTexts(of)).texts) await backend().dropKeptText(of, id, text);
  resetKeptTextsForTests(); setGraphMeta(null); setToasts([]); vi.useRealTimers();
});

it("a minute of typing without a pause writes at most once a second, only its own text, and loses at most the last second", async () => {
  const keep = vi.spyOn(backend(), "keepText");
  const other = keepText(undefined, reply, "another reply");
  await vi.advanceTimersByTimeAsync(1);
  let id: string | undefined, typed = "";
  for (let ms = 0; ms < 60_000; ms += 50) {
    typed += "x";
    id = keepText(id, reply, typed);
    await vi.advanceTimersByTimeAsync(50);
    const file = (await files()).find((text) => text.startsWith("x"))!;
    expect(typed.length - file.length).toBeLessThanOrEqual(1000 / 50);
  }
  const mine = keep.mock.calls.filter(([, kept]) => kept.id !== other);
  expect(mine.length).toBeLessThanOrEqual(61);
  expect(keep.mock.calls.length - mine.length).toBe(1);
  killed();
  await loadKeptTexts();
  expect(shown().some((text) => typed.length - text.length <= 20)).toBe(true);
});

it("a box that is left is written at that moment, not when the second is over", async () => {
  const id = keepText(undefined, reply, "one");
  await vi.advanceTimersByTimeAsync(1);
  keepText(id, reply, "one two");
  await settle(id);
  expect(await files()).toEqual(["one two"]);
});

it("a sent text goes only once what it was sent to is saved; killed before that it is offered again, killed after it is not", async () => {
  let saved = false;
  const id = keepText(undefined, reply, "sent at once");
  sentText(id, async () => saved);
  await vi.advanceTimersByTimeAsync(1);
  expect(shown(), "no box shows it any more").toEqual([]);
  expect(await files()).toEqual(["sent at once"]);
  killed();
  await loadKeptTexts();
  expect(shown()).toEqual(["sent at once"]);
  sentText(waitingTexts()[0].id, async () => saved);
  saved = true;
  await vi.advanceTimersByTimeAsync(5000);
  expect(await files()).toEqual([]);
  killed();
  await loadKeptTexts();
  expect(shown()).toEqual([]);
});

it("a removal comes after the write that is still on its way, and the text does not come back", async () => {
  const real = backend().keepText.bind(backend());
  let land!: () => void;
  vi.spyOn(backend(), "keepText").mockImplementationOnce(async (...args) => { await new Promise<void>((done) => { land = done; }); return real(...args); });
  const id = keepText(undefined, reply, "gone");
  await vi.advanceTimersByTimeAsync(1);
  const dropped = dropText(id);
  land();
  await dropped;
  expect(await files()).toEqual([]);
  await loadKeptTexts();
  expect(shown()).toEqual([]);
});

it("two windows that type on from one text keep both, and Throw away removes the one that was shown", async () => {
  const id = keepText(undefined, reply, "one");
  await settle(id);
  const [file] = (await backend().keptTexts("g")).texts;
  await backend().keepText("g", { ...file, text: "one, the other window" }, "one");
  keepText(id, reply, "one, this window");
  await settle(id);
  expect(await files()).toEqual(["one, the other window", "one, this window"]);
  await loadKeptTexts();
  expect(shown().sort()).toEqual(["one, the other window", "one, this window"]);
  await dropText(id);
  expect(await files()).toEqual(["one, the other window"]);
  // The other window types on after it was shown here: what is thrown away here is not that.
  const theirs = waitingTexts()[0];
  const kept = (await backend().keptTexts("g")).texts[0];
  await backend().keepText("g", { ...kept, text: "one, the other window, more" }, kept.text);
  await dropText(theirs.id);
  await loadKeptTexts();
  expect(shown()).toEqual(["one, the other window, more"]);
});

it("a text belongs to its graph and is offered in no other; one of no graph is offered in each", async () => {
  await settle(keepText(undefined, reply, "for g"));
  await settle(keepText(undefined, { kind: "capture", title: "" }, "captured"));
  graph("other");
  await loadKeptTexts();
  expect(shown()).toEqual(["captured"]);
  graph("g");
  await loadKeptTexts();
  expect(shown().sort()).toEqual(["captured", "for g"]);
});

it("a full disk: one notice, the text counts as unsaved, the older file stays, and it is written once there is room", async () => {
  const id = keepText(undefined, reply, "older");
  await settle(id);
  const failing = full();
  keepText(id, reply, "older and newer");
  expect((await flushKeptTexts()).map(({ text }) => text)).toEqual(["older and newer"]);
  await vi.advanceTimersByTimeAsync(20_000);
  expect(toasts().filter(({ kind }) => kind === "error")).toHaveLength(1);
  expect(await files()).toEqual(["older"]);
  failing.mockRestore();
  await vi.advanceTimersByTimeAsync(5000);
  expect(await files()).toEqual(["older and newer"]);
  expect(await flushKeptTexts()).toEqual([]);
});

it("a full disk does not hold a text that is saved where it was sent", async () => {
  full();
  const id = keepText(undefined, reply, "sent");
  sentText(id, async () => true);
  expect(await flushKeptTexts()).toEqual([]);
});

it("a file that cannot be read, and a folder that cannot be listed, are named", async () => {
  const list = vi.spyOn(backend(), "keptTexts").mockResolvedValue({ texts: [], unreadable: ["kept-text/g/cut.json"] });
  await loadKeptTexts();
  expect(unreadableTexts()).toContain("kept-text/g/cut.json");
  list.mockRejectedValue(new Error("not a directory"));
  await loadKeptTexts();
  expect(unreadableTexts()[0]).toContain("not a directory");
});

it("a listing that was asked for before a text was kept does not remove it", async () => {
  let answer!: () => void;
  const asked = new Promise<void>((done) => { answer = done; });
  vi.spyOn(backend(), "keptTexts").mockImplementationOnce(async () => { await asked; return { texts: [], unreadable: [] }; })
    .mockImplementationOnce(async () => { await asked; return { texts: [], unreadable: [] }; });
  const listing = loadKeptTexts();
  await vi.advanceTimersByTimeAsync(1);
  await settle(keepText(undefined, reply, "typed meanwhile"));
  answer();
  await listing;
  expect(shown()).toEqual(["typed meanwhile"]);
});
