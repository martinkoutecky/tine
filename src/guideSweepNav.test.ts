import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

it("onboards page/subtree folding and macOS mouse/keyboard history (GH #780, #785)", () => {
  const guide = readFileSync("crates/tine-ops/src/guide/templates/tips.md", "utf8");
  for (const text of ["**t o**", "Expand all blocks on current page", "Collapse all blocks on current page",
    "block's subtree", "one Undo step", "Mouse side buttons", "**Cmd+[**", "side-button drag"])
    expect(guide).toContain(text);
});

it("says how much of the window parts take (GH #1092, #1128, #499, #995)", () => {
  const guide = readFileSync("crates/tine-ops/src/guide/templates/keep-context-visible.md", "utf8");
  for (const text of ["three nearest ancestors", "a finger or a pen", "outer fifth of the pane"]) expect(guide).toContain(text);
  expect(readFileSync("crates/tine-ops/src/guide/templates/tips.md", "utf8")).toContain("one box around the block and its children");
});
