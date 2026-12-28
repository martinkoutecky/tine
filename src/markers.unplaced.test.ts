// A marker or priority the parser accepts without a position is reported, so that nobody takes a place for it from
// elsewhere. That the title's writer then leaves the text is held in crates/tine-text (block_regions/title.rs).
import { beforeAll, expect, it, vi } from "vitest";
import { initParser } from "./text/parse";

vi.mock("./interface/wasm/lsdoc_wasm.js", async (importOriginal) => {
  const real = await importOriginal<typeof import("./interface/wasm/lsdoc_wasm.js")>();
  return {
    ...real,
    header_tokens_json: (raw: string, isOrg: boolean): string => {
      const header = JSON.parse(real.header_tokens_json(raw, isOrg));
      return JSON.stringify({ ...header, marker_range: null, priority_range: null });
    },
  };
});

import { headerTokens } from "./markers";

beforeAll(() => initParser());

it("an accepted header token with no position is reported", () => {
  expect(headerTokens("TODO [#B] buy milk")).toMatchObject({ marker: null, priority: null, unplaced: true });
  expect(headerTokens("buy milk").unplaced).toBe(false);
});
