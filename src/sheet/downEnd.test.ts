// KNA-1127-8: property lines under a sheet's title are not on ArrowDown's way. The owner is asked
// through the editors' host, as both block editors ask it.
import { afterEach, beforeAll, expect, it } from "vitest";
import "./gridEditMove";
import { cellHost } from "../editor/hosts";
import { resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { blockRegions, initParser } from "../text/parse";
import type { BlockDto } from "../types";

beforeAll(() => initParser());
afterEach(() => resetStore());
const block = (id: string, raw: string, children: BlockDto[] = []): BlockDto => ({
  id, raw, children, collapsed: false,
  properties: blockRegions(raw, "md").properties.filter(p => p.primary).map(p => [p.key, p.value]),
});

it("ends a sheet title before its property lines, and leaves other blocks whole", () => {
  loadSingle({ name: "P", title: "P", kind: "page", format: "md", pre_block: null, blocks: [
    block("grid", "Grid\ntine.view:: grid\nnote:: x", [block("row", "", [block("cell", "Cell\nfoo:: bar")])]),
    block("plain", "Plain\nfoo:: bar"),
  ] });
  const downEnd = (id: string, text: string, caret = 0) => cellHost().downEnd(id, null, text, caret);
  expect(downEnd("grid", "Grid\nnote:: x")).toBe(4);
  // Already on a property line, or with body text still below: every line counts.
  expect(downEnd("grid", "Grid\nnote:: x", 7)).toBe("Grid\nnote:: x".length);
  expect(downEnd("grid", "Grid\nmore\nnote:: x")).toBe("Grid\nmore\nnote:: x".length);
  expect(downEnd("plain", "Plain\nfoo:: bar")).toBe("Plain\nfoo:: bar".length);
  // A sheet cell's own text is a title.
  const cell = { gridId: "grid", surfaceId: "main", row: 0, col: 0 };
  expect(cellHost().downEnd("cell", cell, "Cell\nfoo:: bar", 0)).toBe(4);
});
