// When the parser stops and is restarted: the debug log keeps why, without the text read, and a text that stopped it
// is not given to it again by another reader.
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { backend } from "../interface";
import "../debug";
import { __tineOnRestart, editor_text_json } from "../interface/wasm/lsdoc_wasm.js";
import { logbookInfo } from "../logbook";
import { headerTokens } from "../markers";
import { clearParseCache, initParser, isQuarantined, parseBlock, parseShown } from "./parse";

const deep = (tail: string) => `${"> ".repeat(1100)}${tail}`;
let restarts: string[] = [];
beforeAll(async () => {
  await initParser();
  __tineOnRestart(name => restarts.push(name));
});
let lines: string[] = [];
beforeEach(() => {
  clearParseCache();
  restarts = [];
  lines = [];
  vi.spyOn(console, "error").mockImplementation(() => {});
  vi.spyOn(backend(), "debugLog").mockImplementation(async line => { lines.push(line); });
});
afterEach(() => vi.restoreAllMocks());

it("writes one line for each restart, with the reading and the parser's reason and no block text", () => {
  parseBlock(deep("SECRET"), false);
  expect(restarts).toEqual(["parse_block_bundle_json", "parse_block_bundle_json"]); // the read and its one retry
  expect(lines).toHaveLength(2);
  for (const line of lines) {
    expect(line).toMatch(/^parser restarted: lsdoc-wasm trap in parse_block_bundle_json: .*quote nesting exceeds/);
    expect(line).not.toMatch(/SECRET|> >/);
  }
});

it("keeps only the class of an exception whose message quotes the text", () => {
  const literals = { [Symbol.iterator]: () => { throw new TypeError("cannot read SECRET block text"); } };
  const regions = { literals, property_regions: literals, properties: literals };
  expect(() => editor_text_json("SECRET block text", false, regions as never, '{"kind":"builtin"}')).toThrow("SECRET");
  expect(lines).toEqual(["parser restarted: lsdoc-wasm exception in editor_text_json: TypeError"]);
});

const readers: Record<string, (text: string) => unknown> = {
  drawn: text => parseBlock(text, false),
  untitled: text => parseBlock(text, false, true),
  found: text => parseShown(text, false),
  marker: text => headerTokens(text, "md"),
  logbook: text => logbookInfo(text, "md"),
};

it.each(["drawn", "untitled", "found"])("no other reader stops the parser on a text the %s read was refused", first => {
  const text = deep(`TODO [#A] ${first}`);
  readers[first](text);
  const after = restarts.length;
  expect(after).toBeGreaterThan(0);
  for (const read of Object.values(readers)) read(text);
  expect(restarts).toHaveLength(after);
  expect(isQuarantined(parseShown(text, false))).toBe(true);
});
