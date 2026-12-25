import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

const guide = (page: string) => readFileSync(`crates/tine-ops/src/guide/templates/${page}.md`, "utf8");

it("the Guide's sheets page says how to turn a Markdown table into a grid (GH #1058)", () => {
  const sheets = guide("sheets");
  for (const detail of ["### Turn a Markdown table into a grid", "`/Markdown table`", "**Turn into a grid**", "formula lines",
    "Column alignment is dropped", "Undo brings the table back", "more than one table", "**Convert to pipe table**",
    "would disappear", "text under the block's title"]) {
    expect(sheets).toContain(detail);
  }
});

it("the Guide names Tine's table as the menus do (GH #1046)", () => {
  for (const page of ["sheets", "structure-repeated-information"]) {
    expect(guide(page)).toContain("**Show children as → Tine table**");
    expect(guide(page)).not.toContain("**Show children as → Table**");
  }
});
