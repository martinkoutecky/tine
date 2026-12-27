import { afterEach, beforeAll, expect, it, vi } from "vitest";
import type { Inline } from "../text/ast";
import { initParser } from "../text/parse";
import { queryItems } from "./queryItems";
import * as wasm from "../interface/wasm/lsdoc_wasm.js";

beforeAll(initParser);
afterEach(() => vi.restoreAllMocks());

function read(raw: string) {
  const nodes: Inline[] = JSON.parse(wasm.parse_inline_json(raw, false));
  const before = JSON.stringify(nodes);
  const items = queryItems(raw)(nodes);
  expect(JSON.stringify(nodes)).toBe(before);
  return items;
}

it("retains a one-brace-short parser token alongside its whole UTF-16 extent", () => {
  expect(read('{{QUERY (task TODO) {:title "One"}}}')).toEqual([{
    inline: { k: "macro", name: "QUERY", args: ['(task TODO) {:title "One"'], span: [0, 35] },
    extent: { start: 0, end: 36, name: "query", argument: '(task TODO) {:title "One"}' },
  }]);
});

it("takes the macro's own closing braces from the text behind it and keeps raw bytes across an escape", () => {
  const items = read('é😀 {{query {:x {:y "b"}}}}} suffix** hé\\*llo **abc**');
  expect(items[1]).toMatchObject({ inline: { span: [7, 28] }, extent: { start: 4, end: 27 } });
  expect(items[2].inline).toMatchObject({ k: "plain", text: "} suffix** hé*llo ", span: [30, 50] });
  expect(items[3].inline.k).toBe("emphasis");
});

it("distinguishes equal arguments by authored bytes and resets each flow's claim", () => {
  const items = queryItems("😀{{query x}}{{query x}}");
  const macro: Inline = { k: "macro", name: "query", args: ["x"] };
  const scan = vi.spyOn(wasm, "query_macro_extents_json");
  expect(items([macro])[0].extent).toBeUndefined();
  expect(scan).not.toHaveBeenCalled();
  for (const start of [15, 4]) {
    expect(items([{ ...macro, span: [start, start + 11] }])[0].extent)
      .toEqual({ start: start - 2, end: start + 9, name: "query", argument: "x" });
  }
  expect(scan).toHaveBeenCalledTimes(1);
});
