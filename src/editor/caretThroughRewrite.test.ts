import { describe, expect, it } from "vitest";
import { offsetThroughRewrite } from "./caretThroughRewrite";

describe("offsetThroughRewrite", () => {
  const before = "DOING";
  const after = "DOING\n:LOGBOOK:\nCLOCK: [x]\n:END:";
  it("keeps an offset before an appended span, including the end of the old text", () => {
    expect(offsetThroughRewrite(before, after, 0)).toBe(0);
    expect(offsetThroughRewrite(before, after, 5)).toBe(5);
  });
  it("shifts an offset after an inserted span by the length change", () => {
    expect(offsetThroughRewrite("DOING task", "DOING\n:LOGBOOK:\n:END: task", 8)).toBe(8 + 16);
  });
  it("sends an offset inside a replaced span to the end of the replacement", () => {
    expect(offsetThroughRewrite("abcXYZdef", "abc12def", 4)).toBe(5);
  });
  it("is the identity when nothing changed", () => {
    expect(offsetThroughRewrite("x", "x", 1)).toBe(1);
  });
  // "|" is the caret, and where it must stand after another program's change of the open block.
  it.each([
    ["a link gets longer before it", "see [[Old]] about it| all", "see [[A new name]] about it| all"],
    ["a state in front", "call Ann| today", "TODO call Ann| today"],
    ["a state in front, a date behind", "TODO call Ann| today", "DONE call Ann| today\nCLOSED: [2026-12-28 Mon]"],
    ["a link before, a word behind", "see [[Old]] and| it", "see [[A new name]] and| it soon"],
    ["a property at the caret", "call Ann|", "call Ann|\nstatus:: x"],
    ["the word at the caret, and one before", "ring Ann tod|ay", "call Ann tod|ay please"],
    ["code: a line above, a line below", "```\nlet a = 1;\nlet b = 2|;\nlet c = 3;\n```", "```\nlet z = 0;\nlet a = 1;\nlet b = 2|;\nlet c = 4;\n```"],
    ["Chinese", "今天给安娜|打电话", "明天给安娜|打电话吧"],
  ])("keeps the caret between the same letters: %s", (_, before, after) => {
    expect(offsetThroughRewrite(before.replace("|", ""), after.replace("|", ""), before.indexOf("|"))).toBe(after.indexOf("|"));
  });
});
