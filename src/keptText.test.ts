// The one holder of typed text that is in no page yet, against a file store that can fail, answer late, or
// belong to two windows at once.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { setGraphMeta } from "./graphSession";
import { dropText, flushKeptTexts, keepText, keptBox, loadKeptTexts, resetKeptTextsForTests, settle, unreadableTexts, waitingTexts, type KeptPlace } from "./keptText";
import { setToasts, toasts } from "./toasts";
import type { GraphMeta } from "./types";

const style: KeptPlace = { kind: "css", global: false, saved: "" };
const graph = (key: string) => setGraphMeta({ key, root: `/${key}` } as unknown as GraphMeta);
const files = async (of: string | null = "g") => (await backend().keptTexts(of)).texts.map(({ text }) => text).sort();
const shown = () => waitingTexts().map(({ text }) => text);
/** Tine ends without a word: only the files are left. */
const killed = () => resetKeptTextsForTests();
const full = () => vi.spyOn(backend(), "keepText").mockRejectedValue(new Error("no space left"));

beforeEach(() => { vi.useFakeTimers(); graph("g"); });
afterEach(async () => {
  vi.restoreAllMocks();
  for (const of of ["g", "other", null]) for (const { id, rev } of (await backend().keptTexts(of)).texts) await backend().dropKeptText(of, id, [rev]);
  resetKeptTextsForTests(); setGraphMeta(null); setToasts([]); vi.useRealTimers();
});

it("a minute of typing without a pause writes at most once a second, only its own text, and loses at most the last second", async () => {
  const keep = vi.spyOn(backend(), "keepText");
  const other = keepText(undefined, style, "another style");
  await vi.advanceTimersByTimeAsync(1);
  let id: string | undefined, typed = "";
  for (let ms = 0; ms < 60_000; ms += 50) {
    typed += "x";
    id = keepText(id, style, typed);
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
  const id = keepText(undefined, style, "one");
  await vi.advanceTimersByTimeAsync(1);
  keepText(id, style, "one two");
  await settle(id);
  expect(await files()).toEqual(["one two"]);
});

it("an open box keeps the title typed in it, whatever another window makes of the file; both stay", async () => {
  await backend().keepText(null, { id: "c.json", rev: "r", place: titled("Monday"), text: "milk", at: 1 }, []);
  await loadKeptTexts();
  const box = keptBox(({ place }) => place.kind === "capture", () => titled(""));
  box.open();
  await backend().keepText(null, { id: "c.json", rev: "theirs", place: titled("Tuesday"), text: "milk", at: 2 }, ["r"]);
  await loadKeptTexts();
  expect(box.waiting()?.place).toEqual(titled("Monday"));
  box.type("milk", { title: "Monday, early" });
  await flushKeptTexts();
  expect(await titles()).toEqual(["Monday, early", "Tuesday"]);
});

it("a removal comes after the write that is still on its way, and the text does not come back", async () => {
  const real = backend().keepText.bind(backend());
  let land!: () => void;
  vi.spyOn(backend(), "keepText").mockImplementationOnce(async (...args) => { await new Promise<void>((done) => { land = done; }); return real(...args); });
  const id = keepText(undefined, style, "gone");
  await vi.advanceTimersByTimeAsync(1);
  const dropped = dropText(id);
  land();
  await dropped;
  expect(await files()).toEqual([]);
  await loadKeptTexts();
  expect(shown()).toEqual([]);
});

it("two windows that type on from one text keep both, and Throw away removes the one that was shown", async () => {
  const id = keepText(undefined, style, "one");
  await settle(id);
  const [file] = (await backend().keptTexts("g")).texts;
  await backend().keepText("g", { ...file, rev: "theirs", text: "one, the other window" }, [file.rev]);
  keepText(id, style, "one, this window");
  await settle(id);
  expect(await files()).toEqual(["one, the other window", "one, this window"]);
  await loadKeptTexts();
  expect(shown().sort()).toEqual(["one, the other window", "one, this window"]);
  await dropText(id);
  expect(await files()).toEqual(["one, the other window"]);
  // The other window types on after it was shown here: what is thrown away here is not that.
  const theirs = waitingTexts()[0];
  const kept = (await backend().keptTexts("g")).texts[0];
  await backend().keepText("g", { ...kept, rev: "theirs, more", text: "one, the other window, more" }, [kept.rev]);
  await dropText(theirs.id);
  await loadKeptTexts();
  expect(shown()).toEqual(["one, the other window, more"]);
});

it("a text belongs to its graph and is offered in no other; one of no graph is offered in each", async () => {
  await settle(keepText(undefined, style, "for g"));
  await settle(keepText(undefined, { kind: "capture", title: "" }, "captured"));
  graph("other");
  await loadKeptTexts();
  expect(shown()).toEqual(["captured"]);
  graph("g");
  await loadKeptTexts();
  expect(shown().sort()).toEqual(["captured", "for g"]);
});

it("a full disk: one notice, the text counts as unsaved, the older file stays, and it is written once there is room", async () => {
  const id = keepText(undefined, style, "older");
  await settle(id);
  const failing = full();
  keepText(id, style, "older and newer");
  expect((await flushKeptTexts()).map(({ text }) => text)).toEqual(["older and newer"]);
  await vi.advanceTimersByTimeAsync(20_000);
  expect(toasts().filter(({ kind }) => kind === "error")).toHaveLength(1);
  expect(await files()).toEqual(["older"]);
  failing.mockRestore();
  await vi.advanceTimersByTimeAsync(5000);
  expect(await files()).toEqual(["older and newer"]);
  expect(await flushKeptTexts()).toEqual([]);
});

it("a full disk does not hold a text that was saved or thrown away", async () => {
  full();
  const id = keepText(undefined, style, "saved");
  await flushKeptTexts();
  void dropText(id);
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
  await settle(keepText(undefined, style, "typed meanwhile"));
  answer();
  await listing;
  expect(shown()).toEqual(["typed meanwhile"]);
});

it.each(["before", "after"])("the first key of a new text %s the folder is asked for stays, though the folder was read without its file and the write is answered first", async (when) => {
  const real = backend().keptTexts.bind(backend()), write = backend().keepText.bind(backend());
  let land!: () => void;
  const read: Array<() => void> = [];
  vi.spyOn(backend(), "keepText").mockImplementationOnce(async (...args) => { await new Promise<void>((done) => { land = done; }); return write(...args); });
  const empty = async () => { await new Promise<void>((done) => { read.push(done); }); return { texts: [], unreadable: [] }; };
  vi.spyOn(backend(), "keptTexts").mockImplementationOnce(empty).mockImplementationOnce(empty).mockImplementation(real);
  const key = async () => { const id = keepText(undefined, style, "a"); await vi.advanceTimersByTimeAsync(1); return id; };
  let id = when === "before" ? await key() : "";
  const listing = loadKeptTexts();
  await vi.advanceTimersByTimeAsync(1);
  if (when === "after") id = await key();
  land();
  await vi.advanceTimersByTimeAsync(1);
  expect(await real("g"), "written and answered").toMatchObject({ texts: [{ text: "a" }] });
  read.forEach((answer) => answer());
  await listing;
  expect(waitingTexts().map((text) => text.id)).toEqual([id]);
  keepText(id, style, "ab");
  await settle(id);
  await loadKeptTexts();
  expect(shown()).toEqual(["ab"]);
  expect(await files()).toEqual(["ab"]);
});

it("a text thrown away while the folder is read does not come back with that reading", async () => {
  const id = keepText(undefined, style, "gone");
  await settle(id);
  const real = backend().keptTexts.bind(backend()), old = await real("g");
  let answer!: () => void;
  const read = new Promise<void>((done) => { answer = done; });
  vi.spyOn(backend(), "keptTexts").mockImplementationOnce(async () => { await read; return { texts: [], unreadable: [] }; })
    .mockImplementationOnce(async () => { await read; return old; }).mockImplementation(real);
  const listing = loadKeptTexts();
  await vi.advanceTimersByTimeAsync(1);
  await dropText(id);
  answer();
  await listing;
  expect(shown()).toEqual([]);
});

const titled = (title: string): KeptPlace => ({ kind: "capture", title });
const titles = async () => (await backend().keptTexts(null)).texts.map(({ place }) => (place as { title: string }).title).sort();

it("another window changes only the title of a capture: the list shows it, and Throw away of the older one leaves it", async () => {
  const id = keepText(undefined, titled("Monday"), "milk");
  await settle(id);
  const older = waitingTexts()[0], [file] = (await backend().keptTexts(null)).texts;
  await backend().keepText(null, { ...file, rev: "theirs", place: titled("Tuesday") }, [file.rev]);
  await dropText(id, older.rev);
  expect(await titles()).toEqual(["Tuesday"]);
  await loadKeptTexts();
  expect(waitingTexts().map((text) => text.place)).toEqual([titled("Tuesday")]);
  // The question was asked about the older one.
  await dropText(waitingTexts()[0].id, older.rev);
  expect(waitingTexts()).toHaveLength(1);
  await dropText(waitingTexts()[0].id);
  expect(await titles()).toEqual([]);
});

it("two windows that change only the title of one capture keep both", async () => {
  const id = keepText(undefined, titled("Monday"), "milk");
  await settle(id);
  const [file] = (await backend().keptTexts(null)).texts;
  await backend().keepText(null, { ...file, rev: "theirs", place: titled("Tuesday") }, [file.rev]);
  keepText(id, titled("Friday"), "milk");
  await settle(id);
  expect(await titles()).toEqual(["Friday", "Tuesday"]);
});

it.each([0, 1])("%i writes reached the disk but were answered with an error: Throw away removes the text for good", async (before) => {
  let id: string | undefined;
  if (before) await settle(id = keepText(undefined, style, "one"));
  const real = backend().keepText.bind(backend());
  const failing = vi.spyOn(backend(), "keepText").mockImplementation(async (...args) => { await real(...args); throw new Error("the folder was not synced"); });
  id = keepText(id, style, "one two");
  await settle(id);
  id = keepText(id, style, "one two three");
  await settle(id);
  expect(await files()).toEqual(["one two three"]);
  await dropText(id);
  expect(await files()).toEqual([]);
  failing.mockRestore();
  killed();
  await loadKeptTexts();
  expect(shown()).toEqual([]);
});

it("a key typed while an earlier write is under way, or while another text is written, is in the file when all is said to be written", async () => {
  const real = backend().keepText.bind(backend());
  let land!: () => void;
  const slow = vi.spyOn(backend(), "keepText").mockImplementation(async (...args) => { await new Promise<void>((done) => { land = done; }); return real(...args); });
  const id = keepText(undefined, style, "A");
  await vi.advanceTimersByTimeAsync(1);
  keepText(id, style, "AB");
  land();
  // The write of "A" is answered; its step has not ended yet, however many turns that takes.
  for (let turns = 0; turns < 8; turns++) {
    slow.mockRestore();
    const flushed = flushKeptTexts();
    await vi.advanceTimersByTimeAsync(0);
    expect(await flushed).toEqual([]);
    expect(await files()).toEqual([`AB${"C".repeat(turns)}`]);
    keepText(id, style, `AB${"C".repeat(turns + 1)}`);
    for (let turn = 0; turn < turns; turn++) await Promise.resolve();
  }
  await flushKeptTexts();
  const other = vi.spyOn(backend(), "keepText").mockImplementationOnce(async (...args) => { await new Promise<void>((done) => { land = done; }); return real(...args); });
  keepText(undefined, style, "another");
  const flushed = flushKeptTexts();
  await vi.advanceTimersByTimeAsync(1);
  keepText(id, style, "last");
  land();
  expect(await flushed).toEqual([]);
  expect(await files()).toEqual(["another", "last"]);
  other.mockRestore();
});

it("a text of a newer Tine, or of a box this one does not know, is listed, never written again, and can be thrown away", async () => {
  const theirs = (id: string, place: unknown) => ({ id, rev: id, place, text: id, at: 1 });
  const strange = [theirs("newer.json", null), theirs("kind.json", { kind: "poem" }), theirs("shape.json", { kind: "css", saved: 5 }),
    theirs("reply.json", { kind: "reply", at: { on: "block", page: "P", kind: "page", raw: "a comment" } })];
  for (const text of strange) await backend().keepText("g", text, []);
  await loadKeptTexts();
  expect(shown().sort()).toEqual(["kind.json", "newer.json", "reply.json", "shape.json"]);
  expect(waitingTexts().map(({ place }) => place.kind)).toEqual(["other", "other", "other", "other"]);
  const keep = vi.spyOn(backend(), "keepText");
  await flushKeptTexts();
  await vi.advanceTimersByTimeAsync(10_000);
  expect(keep).not.toHaveBeenCalled();
  await dropText("kind.json");
  expect(await files()).toEqual(["newer.json", "reply.json", "shape.json"]);
});

it("a file that cannot be read for a moment does not empty the box of its text", async () => {
  const id = keepText(undefined, style, "typed");
  await settle(id);
  vi.spyOn(backend(), "keptTexts").mockResolvedValue({ texts: [], unreadable: [`/app/kept-text/g/${id}`] });
  await loadKeptTexts();
  expect(shown()).toEqual(["typed"]);
});
