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

it("discards markup opened inside a quoted argument and keeps raw bytes across an escape", () => {
  const parse = vi.spyOn(wasm, "query_suffix_json");
  const items = read('é😀 {{query {:x "a }} **mid b"}}} suffix** hé\\*llo **abc**');
  expect(parse).toHaveBeenCalledExactlyOnceWith(" suffix**", false, 36);
  expect(items[1]).toMatchObject({ inline: { span: [7, 24] }, extent: { start: 4, end: 33 } });
  expect(items[2].inline).toEqual({ k: "plain", text: " suffix**", span: [36, 45] });
  expect(items[3].inline).toEqual({ k: "plain", text: " hé*llo ", span: [45, 55], span_map: [[0, 45, 4], [4, 50, 5]] });
});

it("maps nested link label positions without moving displayed offsets", () => {
  const raw = "[**hé\\*llo**](https://a.org)";
  expect(JSON.parse(wasm.query_suffix_json(raw, false, 7))[0].inline).toMatchObject([{
    span: [7, 36], label: [{ span: [8, 20], children: [
      { text: "hé*llo", span: [10, 18], span_map: [[0, 10, 3], [3, 14, 4]] },
    ] }],
  }]);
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

it("uses the supplied suffix byte range on a bounded refusal", () => {
  vi.spyOn(wasm, "query_suffix_json").mockReturnValueOnce("null");
  const items = read('é😀 {{query {:x "a }} **mid b"}}} 😀**');
  expect(items[2].inline).toEqual({ k: "plain", text: " 😀**", span: [36, 43] });
});
