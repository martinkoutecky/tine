import { beforeAll, expect, it } from "vitest";
import { initParser, parseBlock, soleBlockMacro } from "../text/parse";

beforeAll(() => initParser());

it("the sole macro is the tree's own node, its span in stored bytes", () => {
  for (const [raw, format] of [
    ["  {{query (task TODO)}}", "md"],
    ["\t{{embed [[p]]}}  ", "md"],
    ["{{query (task TODO)}}", "org"],
  ] as const) {
    const macro = soleBlockMacro(raw, format);
    expect(macro?.name, raw).toBe(raw.includes("query") ? "query" : "embed");
    const span = macro!.span!;
    expect(raw.slice(span[0], span[1]).startsWith("{{"), raw).toBe(true);
    const inline = (parseBlock(raw, format === "org")[0] as { inline: unknown[] }).inline;
    expect(inline).toContainEqual(macro);
  }
  expect(soleBlockMacro("text and {{query (task TODO)}}", "md")).toBeNull();
});
