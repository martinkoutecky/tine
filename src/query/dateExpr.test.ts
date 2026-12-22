import { describe, it, expect } from "vitest";
import { previewDate } from "../text";
import { betweenFilter, filterPhrase } from "./queryBuilder";
import { resolve_date_token } from "../interface/wasm/lsdoc_wasm.js";
import golden from "../../tests/fixtures/i12-date-token-golden.json";

// Fixed reference so relative math is deterministic: 2026-06-16.
const TODAY = new Date(2026, 5, 16);
const resolve = (tok: string, d = TODAY): number | null =>
  resolve_date_token(tok, d.getFullYear(), d.getMonth() + 1, d.getDate()) ?? null;

describe("resolve_date_token + previewDate", () => {
  it("keywords", () => {
    expect(resolve("today")).toBe(20260616);
    expect(resolve("now")).toBe(20260616);
    expect(resolve("yesterday")).toBe(20260615);
    expect(resolve("tomorrow")).toBe(20260617);
  });

  it("relative durations (mirrors parse_relative)", () => {
    expect(resolve("-7d")).toBe(20260609);
    expect(resolve("+7d")).toBe(20260623);
    expect(resolve("-30d")).toBe(20260517);
    expect(resolve("-1m")).toBe(20260516);
    expect(resolve("+1y")).toBe(20270616);
    expect(resolve("-1w")).toBe(20260609);
  });

  it("clamps month overflow like add_months", () => {
    // Mar 31 minus 1 month → clamp to last day of Feb.
    expect(resolve("-1m", new Date(2026, 2, 31))).toBe(20260228);
    // Jan 31 minus 1 month → Dec 31 of the previous year (no clamp needed).
    expect(resolve("-1m", new Date(2026, 0, 31))).toBe(20251231);
  });

  it("ISO and journal-title forms (including full English month names)", () => {
    expect(resolve("2026-01-01")).toBe(20260101);
    expect(resolve("Jun 16th, 2026")).toBe(20260616);
    expect(resolve("Jan 1st, 2021")).toBe(20210101);
    expect(previewDate("June 16th, 2026", TODAY)).toBe("Jun 16th, 2026");
    expect(previewDate("JUNE 16th, 2026", TODAY)).toBe("Jun 16th, 2026");
    expect(previewDate("January 1st, 2026", TODAY)).toBe("Jan 1st, 2026");
    expect(previewDate("September 3rd, 2026", TODAY)).toBe("Sep 3rd, 2026");
    expect(previewDate("March 15th, 2026", TODAY)).toBe("Mar 15th, 2026");
  });

  it("returns null / blank for unresolvable tokens; a byte mark belongs to a token, not to a page title", () => {
    expect(resolve("Some Page")).toBeNull();
    expect(resolve("")).toBeNull();
    expect(resolve("garbage")).toBeNull();
    expect(previewDate("\uFEFFtoday", TODAY)).toBe("");
    expect(previewDate("today\uFEFF", TODAY)).toBe("");
    expect(previewDate("\uFEFFJun 16th, 2026", TODAY)).toBe("Jun 16th, 2026");
  });

  it("rejects impossible calendar dates and handles negative / low years", () => {
    expect(resolve("2026-02-31")).toBeNull();
    expect(resolve("2026-13-01")).toBeNull();
    expect(resolve("2026-00-10")).toBeNull();
    expect(resolve("2026-02-28")).toBe(20260228);
    expect(resolve("0099-01-01")).toBe(990101);
    expect(previewDate("0099-01-01", TODAY)).toBe("Jan 1st, 0099");
    expect(previewDate("0000-02-29", TODAY)).toBe("Feb 29th, 0000");
    expect(previewDate("-10000y", TODAY)).toBe("Jun 16th, -7974");
  });

  it("previewDate renders or blanks", () => {
    expect(previewDate("-30d", TODAY)).toBe("May 17th, 2026");
    expect(previewDate("Some Page", TODAY)).toBe("");
  });

  it("boundWords keeps raw tokens that the native resolver rejects", () => {
    const phraseText = (tok: string) =>
      filterPhrase(betweenFilter("journal", tok, "today")).map((s) => s.text).join("");
    expect(phraseText("-7D")).toContain("-7D to today");
    expect(phraseText("-99999999d")).toContain("-99999999d to today");
    expect(phraseText("-5d")).toContain("5 days ago to today");
  });

  it("respects custom and slashed journal title formats", () => {
    expect(resolve_date_token("18.12.2026", 2026, 6, 16, "yyyy_MM_dd", "dd.MM.yyyy")).toBe(20261218);
    expect(resolve_date_token("18.12.2026", 2026, 6, 16, "yyyy_MM_dd", "/dd.MM.yyyy/")).toBe(20261218);
    expect(resolve_date_token("/18.12.2026/", 2026, 6, 16, "yyyy_MM_dd", "/dd.MM.yyyy/")).toBe(20261218);
    expect(resolve_date_token("2026_11_04", 2026, 6, 16, "yyyy_MM_dd", "yyyy_dd_MM")).toBe(20260411);
  });
});

// I-12: `tine_query::resolve_date_token` (via lsdoc-wasm) is the single owner;
// this test drives the wasm entry directly against the shared golden file.
describe("wasm resolve_date_token agrees with the native date-token golden", () => {
  it("resolves every recorded case to the recorded ordinal", () => {
    const mismatches: string[] = [];
    for (const c of golden.cases) {
      const y = Math.trunc(c.today / 10000);
      const m = Math.trunc((c.today % 10000) / 100);
      const d = c.today % 100;
      const got = resolve_date_token(c.token, y, m, d) ?? null;
      if (got !== c.ordinal) mismatches.push(`today ${c.today} token ${JSON.stringify(c.token)}: golden ${c.ordinal}, wasm ${got}`);
    }
    expect(mismatches).toEqual([]);
  });
});
