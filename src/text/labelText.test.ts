import { beforeAll, expect, it } from "vitest";
import type { Inline } from "./ast";
import { labelText } from "./labelText";
import { initParser, parseBlock } from "./parse";

beforeAll(async () => { await initParser(); });

const read = (raw: string, org: boolean) => {
  const block = parseBlock(raw, org)[0];
  const inlines = "inline" in block ? block.inline as Inline[] : [];
  return [labelText(inlines, "drawn"), labelText(inlines, "bare")];
};

it.each([
  ["a **b _i_** `c` #t #[[two words]]", false, "a b i c #t #two words", "a b i c t two words"],
  ["[**this**](Page) [[Page]]", false, "this Page", "this Page"],
  ["[shown](((6512f0a2-1111-4111-8111-111111111111))) ((6512f0a2-1111-4111-8111-111111111111))", false,
    "shown 6512f0a2-1111-4111-8111-111111111111", "shown 6512f0a2-1111-4111-8111-111111111111"],
  ["[](https://a.test/x) [l](https://a.test)", false, "https://a.test/x l", "a.test/x l"],
  ["[[a [[b]] c]] \\Delta $x^2$ {{m a}}", false, "[[a [[b]] c]] Δ x^2 ", "[[a [[b]] c]] Δ x^2 "],
  ["=v= ~c~ [[P][l /i/]] #t <<goal>>", true, "v c l i #t goal", "v c l i t goal"],
] as const)("reads the label text of %s", (raw, org, drawn, bare) => {
  expect(read(raw, org)).toEqual([drawn, bare]);
});

it("reads nothing from a missing label or an empty link part", () => {
  const link: Inline = { k: "link", full: "", url: { type: "complex", protocol: "x" } };
  expect(labelText([link, { k: "tag", children: [] }], "bare")).toBe("");
});
