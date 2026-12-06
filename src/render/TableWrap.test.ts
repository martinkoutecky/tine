import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { relative } from "node:path";
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const source = (file: string) => process.env.QBG_TEST_BASE
  ? execFileSync("git", ["show", `${process.env.QBG_TEST_BASE}:${relative(process.cwd(), fileURLToPath(new URL(file, import.meta.url)))}`], { encoding: "utf8" })
  : readFileSync(new URL(file, import.meta.url), "utf8");

describe("table layout onboarding", () => {
  it("explains how to use links and controls in sheet cells", () => {
    const guide = source("../../crates/tine-guide/src/templates/sheets.md");
    expect(guide).toContain("Use links and controls such as date chips directly in sheet cells");
  });

  it("explains expansion before wrapping and local overflow (GH #802)", () => {
    const guide = source("../../crates/tine-guide/src/templates/sheets.md");
    expect(guide).toContain("then wrap cell text to fit the pane");
    expect(guide).toContain("Only content that cannot wrap");
    expect(guide).toContain("tables inside a sheet cell stay within that cell");
    expect(guide).toContain("A table in a query box or a sidebar item never leaves its box");
  });
});

describe("UI-LP-FIX onboarding", () => {
  it("the Guide explains journals-off home and comma-separated property links", () => {
    const tips = source("../../crates/tine-guide/src/templates/tips.md");
    expect(tips).toContain("`:feature/enable-journals? false`");
    expect(tips).toContain("in place of **Journals**");
    const queries = source("../../crates/tine-guide/src/templates/queries.md");
    expect(queries).toContain("Each comma item of those properties is also its own page link");
  });
});

describe("pane table layout ownership (I-12)", () => {
  it("routes Markdown/Org and query tables through the shared TableWrap viewport", () => {
    for (const file of ["./body.tsx", "../components/QueryLegacyTable.tsx", "../components/QueryResultParts.tsx", "../components/Macro.tsx"]) {
      const text = source(file);
      expect(text, `I-12: ${file} must use TableWrap.tsx, the pane table layout owner`).toContain("<TableWrap>");
      expect(text).not.toContain('<div class="md-table-wrap">');
    }
  });
  it("contains tables nested inside sheet cells", () => {
    expect(source("./TableWrap.tsx")).toContain('el.closest(".sheet-cell")');
    expect(source("../components/SheetContainer.tsx")).toContain('!nested');
  });
  it("shares pane geometry with sheets and enables it by default", () => {
    const text = source("../components/SheetContainer.tsx");
    expect(text).toContain("tableBleedGeometry(");
    expect(text).toContain("props.allowBreakout !== false && !nested");
  });
});
