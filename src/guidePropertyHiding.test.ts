import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
it("the Guide explains hidden metadata, preservation and the remaining edit surface", () => {
  const guide = readFileSync("crates/tine-ops/src/guide/templates/tips.md", "utf8");
  expect(guide).toContain("first nonblank ID");
  expect(guide).toContain("Use **Copy** on the error message");
  for (const text of ["**Hidden metadata**", ":block-hidden-properties", "clearing the visible text keeps the original hidden property lines", "Use **Properties…** to change or remove hidden values", "Logseq's `icon`, `title` and `filters` stay hidden there"]) expect(guide).toContain(text);
});
