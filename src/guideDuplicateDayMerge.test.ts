import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

it("explains that opening a duplicate day after Merge shows both files' blocks", () => {
  const page = readFileSync("crates/tine-ops/src/guide/templates/files-external-edits-backups.md", "utf8");
  expect(page).toContain("After **Merge**, opening the day shows the blocks from both files.");
  expect(page).toContain("A day already on screen refreshes too; an edit in progress keeps its input.");
});

it("explains how to finish a review when a copy would share a block ID", () => {
  const page = readFileSync("crates/tine-ops/src/guide/templates/files-external-edits-backups.md", "utf8");
  expect(page).toContain("Tine keeps the conflict open");
  expect(page).toContain("Choose one version of the block or correct the IDs");
});
