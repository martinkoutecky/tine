import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
it("the Guide teaches committing complete planning drafts and configured journal date links", () => {
  const guide = readFileSync("crates/tine-guide/src/templates/journals-tasks-scheduling.md", "utf8");
  for (const outcome of ["Click a day to select it", "**Done** or clicking outside applies the chosen date, time, and repeat together", "**Escape** cancels all pending changes", "**/Date picker**", "graph's journal title format", "**/Tomorrow**", "**/Yesterday**"]) expect(guide).toContain(outcome);
});

it("the Guide explains how to reopen a day from the sidebar or Recent", () => {
  const guide = readFileSync("crates/tine-guide/src/templates/journals-tasks-scheduling.md", "utf8");
  expect(guide).toContain("**Open as page** in the sidebar card's menu");
  expect(guide).toContain("appears in **Recent** and the **Quick Switcher**, even if you leave it blank");
  expect(guide).toContain("Reopening that date follows its current journal file");
  expect(guide).toContain("Tine remembers that file when you reopen it");
});
