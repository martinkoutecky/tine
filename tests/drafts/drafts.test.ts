// What is written in a cell and refused stays in sight, whatever he has done there before the answer came, and a window that
// closes ends its waiting (ui/src/shell/drafts.ts). Run by `bin/walls --test`.
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import test from "node:test";
import type { What } from "../../ui/src/channel/index.ts";

/** What it asks of the window: only the words. */
const STANDS_IN = new Map([
  ["../speech", "export const say = (key) => key;"],
  ["../channel", `export { each } from ${JSON.stringify(new URL("../../ui/src/channel/alone.ts", import.meta.url).href)};`],
  ["./look", "export const nameOfField = (field) => field;"],
]);
registerHooks({
  resolve: (name, from, next) => (STANDS_IN.has(name) ? { url: `data:text/javascript,${encodeURIComponent(STANDS_IN.get(name)!)}`, shortCircuit: true } : next(name, from)),
});
Object.assign(globalThis, { window: { addEventListener: () => {} } });
const { Drafts } = await import("../../ui/src/shell/drafts.ts");

const CELL = { page: 1, pageName: "p", block: 2, field: { Property: "owner" }, was: 3, text: "Ivo", row: "paint" } as never;
const moment = (): Promise<void> => new Promise((come) => setTimeout(come));

function begin() {
  const answers: ((why: "ChangedByOthers" | null) => void)[] = [];
  const told = new Map<string, string>();
  const asked: What[] = [];
  let settled = 0;
  const drafts = new Drafts({ answersStand: (take: () => void) => take() } as never, (what: What) => (asked.push(what), new Promise((come) => answers.push(come as never))), {
    refused: (name: string, draft: { text: string } | null) => void (draft ? told.set(name, draft.text) : told.delete(name)),
    why: () => "because",
    tell: () => {},
    homeless: () => {},
    changed: () => {},
    settled: () => void settled++,
  });
  const says = (text: string): void => {
    drafts.open(CELL, text);
    drafts.leave(CELL);
  };
  return { drafts, asked, told, says, settled: () => settled, answer: async (why: "ChangedByOthers" | null) => (answers.shift()!(why), await moment()) };
}

for (const [how, goes] of [["Escape", "drop"], ["Tab", "leave"]] as const)
  test(`refused after the cell was opened once more and left by ${how}`, async () => {
    const { drafts, told, says, answer } = begin();
    says("mine");
    drafts.open(CELL, null);
    drafts[goes](CELL);
    await answer("ChangedByOthers");
    assert.deepEqual([...told.values()], ["mine"]);
    assert.equal(drafts.of(CELL)?.text, "mine");
  });

test("what he wrote later stands where the first was refused", async () => {
  const { drafts, told, says, answer } = begin();
  says("one");
  says("two");
  await answer("ChangedByOthers");
  await answer(null);
  assert.deepEqual([drafts.of(CELL), told.size], [null, 0]);
});

/** S077: the column gets another name, here or in another window, while he writes in it or what he wrote is on its way. */
const RENAMED = { old: "owner", new: "lead", rows: [{ page: 1, block: 2 }] } as never;
const MOVED = { ...(CELL as object), field: { Property: "lead" } } as never;

test("what he is writing goes along with its column", async () => {
  const { drafts, asked, told, answer } = begin();
  drafts.open(CELL, "mi");
  drafts.renamed(RENAMED);
  drafts.write(MOVED, "mine");
  drafts.leave(MOVED);
  assert.partialDeepStrictEqual(asked.at(-1), { SetCells: { cells: [{ field: { Property: "lead" }, to: "mine", was: 3 }] } });
  assert.equal(drafts.of(CELL), null);
  await answer("ChangedByOthers");
  drafts.renamed({ old: "lead", new: "owner", rows: [{ page: 1, block: 2 }] } as never); // by Undo
  assert.deepEqual([drafts.of(CELL)?.text, [...told.values()]], ["mine", ["mine"]]);
});

test("what came to the core after the renaming is sent once more, to the new name", async () => {
  const { drafts, asked, told, says, answer } = begin();
  says("mine");
  drafts.renamed(RENAMED);
  await answer("ChangedByOthers");
  assert.partialDeepStrictEqual(asked.at(-1), { SetCells: { cells: [{ field: { Property: "lead" }, to: "mine", was: 3 }] } });
  assert.equal(drafts.of(MOVED)?.is, "sent");
  await answer(null);
  assert.deepEqual([asked.length, drafts.of(MOVED), told.size], [2, null, 0]);
});

test("an answer that knows only of what he wrote before that", () => {
  const { drafts, says, asked } = begin();
  says("One");
  says("OneTwo");
  const late = { ...(CELL as object), was: 9, text: "One" } as never;
  assert.equal(drafts.open(late, null).text, "OneTwo");
  drafts.write(late, "OneTwoThree");
  drafts.leave(late);
  assert.partialDeepStrictEqual(asked.at(-1), { SetCells: { cells: [{ was: 9, or: "OneTwo", to: "OneTwoThree" }] } });
  assert.equal(drafts.newer({ ...(late as object), was: 10, text: "theirs" } as never), null, "another's word is shown");
});

test("the same, and that answer came while he was writing", async () => {
  const { drafts, says, answer } = begin();
  says("One");
  drafts.open(CELL, null);
  await answer(null); // all that is drawn knows of "One" now
  drafts.write(CELL, "OneTwo");
  drafts.leave(CELL);
  assert.equal(drafts.newer({ ...(CELL as object), was: 9, text: "One" } as never), "OneTwo");
});

for (const [how, goes] of [
  ["Escape on the cell", ["drop"]],
  ["Enter and Escape", ["open", "drop", "drop"]],
  ["Enter, and his own words off again", ["open", "writes", "leave"]],
  ["the notice", ["forget"]],
] as const)
  test(`the closing window goes on once the refused is put away by ${how}`, async () => {
    const { drafts, told, says, settled, answer } = begin();
    says("mine");
    assert.equal(drafts.closes(), "waits");
    await answer("ChangedByOthers");
    assert.equal(drafts.closes(), "unread");
    const before = settled();
    for (const does of goes) {
      if (does === "open") drafts.open(CELL, null);
      else if (does === "writes") drafts.write(CELL, "Ivo");
      else if (does === "forget") drafts.forget([...told.keys()][0]!);
      else drafts[does](CELL);
    }
    await moment();
    assert(settled() > before, "the window hears of it");
    assert.equal(drafts.closes(), "goes");
  });

test("what was written in a box keeps its text when refused until dismissed, including during close", async () => {
  const { drafts, told, answer } = begin();
  const draft = { row: "work", field: "filter", text: "cost >" };
  drafts.leaveBox(draft, { SetAnswerLook: {} } as never);
  drafts.leaveBox({ ...draft, text: "cost > 5" }, "claimed");
  assert.equal(drafts.closes(), "waits");
  await answer("ChangedByOthers");
  assert.equal(drafts.closes(), "unread");
  assert.deepEqual([...told.values()].sort(), ["cost >", "cost > 5"]);
  assert.deepEqual(drafts.left().map(d => d.text).sort(), ["cost >", "cost > 5"]);
  for (const name of told.keys()) drafts.forget(name);
  assert.equal(drafts.closes(), "goes");
});
