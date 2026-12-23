// GH #1090: what the box of a live conflict keeps when its two texts are compared again.
import { describe, expect, it } from "vitest";
import { PRE, carryChoices, carryUnfolded } from "./conflictChoices";
import type { DiffRow, SyncConflictDiff } from "../interface/ipc.gen";

const row = (id: string, mine: string | null, theirs: string | null, more: Partial<DiffRow> = {}): DiffRow => ({
  id, kind: mine === null ? "removed" : theirs === null ? "added" : mine === theirs ? "unchanged" : "modified",
  mine: mine === null ? null : { uuid: "", text: mine, child_count: 0 },
  theirs: theirs === null ? null : { uuid: "", text: theirs, child_count: 0 }, children: [], ...more });
const diff = (rows: DiffRow[], pre: [string, string] = ["", ""]): SyncConflictDiff => ({ base_rev: "", conflict_rev: "", rows,
  mine_pre: pre[0], theirs_pre: pre[1], pre_differs: pre[0] !== pre[1], blocks_identical: false });
const carry = (before: DiffRow[], after: DiffRow[], chosen: string[]) => {
  const out = carryChoices(diff(before), diff(after), new Set(chosen), Object.fromEntries(chosen.map((id) => [id, "theirs"])));
  return [[...out.chosen], out.decisions, out.lost];
};

describe("choices on a comparison read again", () => {
  it("a choice follows the only row with its texts, wherever it moved, below an unchanged row too", () => {
    const before = [row("0", "a", "b"), row("1", "c", "c", { children: [row("1.0", null, "e")] })];
    const after = [row("0", null, "new"), row("1", "a", "b"), row("2", "c", "c", { children: [row("2.0", null, "e")] })];
    expect(carry(before, after, ["0", "1.0"])).toEqual([["1", "2.0"], { 0: "theirs", 1: "theirs", "2.0": "theirs" }, false]);
    expect(carry(before, after, [])).toEqual([[], { 0: "theirs", 1: "both", "2.0": "theirs" }, false]);
  });

  it("a changed kind, text or counted block, and equal rows on either side, lose it", () => {
    const one = [row("0", "a", null, { below: "x" })];
    for (const after of [[row("0", "a", null, { below: "y" })], [row("0", "a2", null, { below: "x" })], [row("0", "a", "b")],
      [...one, row("1", "a", null, { below: "x" })]])
      expect(carry(one, after, ["0"]).filter((_, i) => i !== 1)).toEqual([[], true]);
    const two = [row("0", "a", "b"), row("1", "a", "b")];
    expect(carry(two, two, ["0"])).toEqual([[], { 0: "both", 1: "both" }, true]);
    expect(carry(two, [row("0", "a", "a"), two[1]], ["1"])).toEqual([[], { 1: "both" }, true]);
  });

  it("a row that is gone owes nothing, but one that may have become the new row does", () => {
    const before = [row("0", "a", "b"), row("1", "c", "d")];
    expect(carry(before, [row("0", "a", "a"), before[1]], ["0", "1"])).toEqual([["1"], { 1: "theirs" }, false]);
    expect(carry(before, [before[1]], ["0"])).toEqual([[], { 1: "both" }, false]);
    expect(carry(before, [row("0", "a", "a"), row("1", "c", "d2")], ["0"])).toEqual([[], { 1: "both" }, true]);
  });

  it("the page's properties follow the same rule", () => {
    const at = (before: [string, string], after: [string, string]) => {
      const { chosen, lost } = carryChoices(diff([], before), diff([], after), new Set([PRE]), {});
      return [chosen.has(PRE), lost];
    };
    expect(at(["1", "2"], ["1", "2"])).toEqual([true, false]);
    expect(at(["1", "2"], ["1", "3"])).toEqual([false, true]);
    expect(at(["1", "2"], ["2", "2"])).toEqual([false, false]);
  });

  it("an unfolded row stays unfolded by its texts, and a changed one by its place", () => {
    const before = [row("0", "a", "b"), row("1", "c", "d")];
    expect([...carryUnfolded(before, [row("0", "n", "m"), row("1", "a", "b"), row("2", "c", "d")], new Set(["0"]))]).toEqual(["1"]);
    expect([...carryUnfolded(before, [row("0", "a", "b2"), row("1", "c", "d")], new Set(["0"]))]).toEqual(["0"]);
  });
});
