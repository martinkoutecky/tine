// A marker or priority the parser accepts without a position: the writers that
// splice at the header tokens leave the text unchanged rather than add a second
// token next to the one they cannot place.
import { beforeAll, describe, expect, it, vi } from "vitest";
import { initParser } from "./render/parse";

vi.mock("./render/wasm/lsdoc_wasm.js", async (importOriginal) => {
  const real = await importOriginal<typeof import("./render/wasm/lsdoc_wasm.js")>();
  return {
    ...real,
    header_tokens_json: (raw: string, isOrg: boolean): string => {
      const header = JSON.parse(real.header_tokens_json(raw, isOrg));
      return JSON.stringify({ ...header, marker_range: null, priority_range: null });
    },
  };
});

import { headerSpliceable, headerTokens } from "./markers";
import { cycleMarker, setMarker } from "./editor/marker";
import { setPriority } from "./editor/format";

beforeAll(() => initParser());

describe("an accepted header token with no position", () => {
  it("is reported, and no writer splices at it", () => {
    const raw = "TODO [#B] buy milk";
    expect(headerTokens(raw)).toMatchObject({ marker: null, priority: null, unplaced: true });
    expect(headerSpliceable(raw)).toBe(false);
    expect(setPriority(raw, "A")).toBe(raw);
    expect(setPriority(raw, null)).toBe(raw);
    expect(setMarker(raw, "DONE")).toBe(raw);
    expect(cycleMarker(raw, "todo")).toEqual({ raw, delta: 0 });
  });

  it("does not stop a writer on a block without a header token", () => {
    expect(headerSpliceable("buy milk")).toBe(true);
    expect(setMarker("buy milk", "TODO")).toBe("TODO buy milk");
    expect(setPriority("buy milk", "A")).toBe("[#A] buy milk");
  });
});
