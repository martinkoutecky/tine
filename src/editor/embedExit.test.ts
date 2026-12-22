import { afterEach, beforeAll, expect, it } from "vitest";
import { editingId, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { initParser } from "../text/parse";
import { navigateBlockVertical } from "./editorNavigation";

beforeAll(initParser);
afterEach(resetStore);

it("Up from an embed's first block goes to the row above its host, a comment's included", () => {
  const blk = (id: string, raw: string, children: unknown[] = []) => ({ id, raw, collapsed: false, children });
  loadSingle({ id: "pages/N.md", name: "N", title: "N", kind: "page", rev: "r", format: "md", pre_block: null, blocks: [
    blk("x", "source"), blk("above", "above"),
    blk("p", "para", [{ ...blk("host", "{{embed ((x))}}\ntine.quote:: para"), properties: [["tine.quote", "para"]] }]),
  ] } as never);
  const up = navigateBlockVertical(false, 0, 0, {
    id: "x", surface: "embed", navigationSurface: null, scope: null, embedExit: { hostBlockId: "host", firstRoot: () => "x" },
    viewPrev: () => null, viewNext: () => null, text: () => "source", commit: () => {}, editor: () => null as never, current: () => true,
  });
  expect(up).toBe(true);
  expect(editingId()).toBe("p");
});
