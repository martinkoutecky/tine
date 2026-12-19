// The daily-template owner never settles a conflict on the user's behalf
// (review 84e0efda5 F1): choosing the disk side silently would discard text
// the user typed into the installed template before a sync write landed. A
// conflicted today stays conflicted until the user picks a side in the bar.
import { expect, it } from "vitest";
import fs from "node:fs";
import path from "node:path";

it("the journal template owner in graph.ts calls no resolveConflict", () => {
  const source = fs.readFileSync(path.resolve(__dirname, "graph.ts"), "utf8");
  expect(source).not.toMatch(/\bresolveConflict\s*\(/);
});
