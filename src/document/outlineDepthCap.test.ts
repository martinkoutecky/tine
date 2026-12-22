import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { backend } from "../interface/backend";
import type { BlockDto, PageDto } from "../types";
import { OUTLINE_MAX_SOURCE_CHARS, fitsUnderDepthCap, parseOutline, type OutlineNode } from "../text/outline";
import { outlineMaxDepth, outlineDepth } from "../text/outlineDepth.test.support";
import { exportOutline, DEFAULT_EXPORT_OPTIONS } from "../render/export/exportText";
import { exportHtml } from "../render/export/exportHtml";
import { exportOpml } from "../render/export/exportOpml";
import { initParser } from "../text/parse";
import { pasteOutlineInto } from "../tests/pasteOutline";
import { doc } from "./model";
import { pageToDto } from "./convert";
import { loadFeed, loadedPage, mergeWithPrev, mergeWithNext, insertOutlineAfter, insertOutlineChildren, insertEmptyChildBlock, replaceChildOrders, splitBlock, captureToPage, blockSubtreeMarkdown, buildClipboardPayload, exportNodesFor, indentBlock, moveBlocksRelative, resetStore } from ".";

// og 15b (I-22 / I-4): the frontend's one outline ceiling is the backend's
// admission cap. A benign page AT the cap loads, serializes, exports and
// re-pastes; every outline inserter refuses a result one level deeper, so the
// recursive consumers never see more than the cap.

beforeAll(() => initParser());
afterEach(() => {
  resetStore();
  vi.restoreAllMocks();
});

const id = (n: number) => `00000000-0000-4000-8000-${n.toString(16).padStart(12, "0")}`;

function deepDto(levels: number): BlockDto[] {
  let node: BlockDto = { id: id(levels), raw: `level ${levels} [[Tag]]`, collapsed: false, children: [] };
  for (let level = levels - 1; level >= 1; level--) {
    node = { id: id(level), raw: `level ${level}\nsecond line`, collapsed: false, children: [node] };
  }
  return [node];
}

function deepOutline(levels: number): OutlineNode[] {
  let node: OutlineNode = { raw: `leaf ${levels}`, children: [] };
  for (let level = levels - 1; level >= 1; level--) node = { raw: `node ${level}`, children: [node] };
  return [node];
}

const page = (name: string, blocks: BlockDto[]): PageDto => ({ name, kind: "page", title: name, pre_block: null, blocks, format: "md" });

function subtreeSize(): number {
  return Object.keys(doc.byId).length;
}

describe("outline depth cap", () => {
  it("matches the 128-level master ceiling", () => {
    expect(fitsUnderDepthCap(0, deepOutline(128))).toBe(true);
    expect(fitsUnderDepthCap(0, deepOutline(129))).toBe(false);
    expect(fitsUnderDepthCap(1, deepOutline(128))).toBe(false);
  });

  it("loads, serializes, exports and re-pastes a benign page exactly at the cap", () => {
    loadFeed([page("Deep", deepDto(outlineMaxDepth())), page("Target", [{ id: id(9000), raw: "anchor", collapsed: false, children: [] }])]);
    const dto = pageToDto("Deep")!;
    let depth = 0;
    for (let level: BlockDto[] = dto.blocks; level.length; level = level[0].children) depth++;
    expect(depth).toBe(outlineMaxDepth());

    const root = loadedPage("Deep")!.roots[0];
    const nodes = exportNodesFor([root]);
    expect(exportOutline(nodes, DEFAULT_EXPORT_OPTIONS)).toContain(`level ${outlineMaxDepth()}`);
    expect(exportHtml(nodes, { stripLinks: false, removeEmphasis: false, removeTags: false })).toContain(`level ${outlineMaxDepth()}`);
    expect(exportOpml(nodes, { stripLinks: false, removeEmphasis: false, removeTags: false })).toContain(`level ${outlineMaxDepth()}`);
    expect(buildClipboardPayload([root])).not.toBeNull();

    const markdown = blockSubtreeMarkdown(root);
    const reparsed = parseOutline(markdown);
    expect(outlineDepth(reparsed)).toBe(outlineMaxDepth());
    const anchor = loadedPage("Target")!.roots[0];
    expect(insertOutlineAfter(anchor, reparsed)).not.toBe(anchor);
    const pasted = pageToDto("Target")!.blocks[1];
    let pastedDepth = 0;
    for (let level: BlockDto[] = [pasted]; level.length; level = level[0].children) pastedDepth++;
    expect(pastedDepth).toBe(outlineMaxDepth());
  });

  it("every inserter refuses a result one level past the cap and accepts one at it", () => {
    loadFeed([page("Host", [{ id: id(1), raw: "host", collapsed: false, children: [] }, { id: id(2), raw: "", collapsed: false, children: [] }])]);
    const [host, empty] = loadedPage("Host")!.roots;
    const before = subtreeSize();

    // Children of a root land at depth 2.
    expect(insertOutlineChildren(host, deepOutline(outlineMaxDepth()))).toBeNull();
    expect(insertOutlineAfter(host, deepOutline(outlineMaxDepth() + 1))).toBeNull();
    expect(pasteOutlineInto(empty, deepOutline(outlineMaxDepth() + 1))).toBeNull();
    expect(subtreeSize()).toBe(before);

    expect(insertOutlineChildren(host, deepOutline(outlineMaxDepth() - 1))).not.toBeNull();
    pasteOutlineInto(empty, deepOutline(outlineMaxDepth()));
    expect(doc.byId[empty].raw).toBe("node 1");
    expect(doc.byId[empty].children).toHaveLength(1);
  });

  it("a hostile, very deep pasted outline is refused without overflowing the stack", () => {
    loadFeed([page("Host", [{ id: id(1), raw: "host", collapsed: false, children: [] }])]);
    const host = loadedPage("Host")!.roots[0];
    const before = subtreeSize();
    const nodes = deepOutline(50_000);
    expect(() => insertOutlineAfter(host, nodes)).not.toThrow();
    expect(insertOutlineChildren(host, nodes)).toBeNull();
    expect(subtreeSize()).toBe(before);
  });

  it("indent and reparent refuse a subtree that would cross the cap", async () => {
    loadFeed([page("Deep", [
      { id: id(900), raw: "host", collapsed: false, children: [] },
      ...deepDto(outlineMaxDepth()),
    ])]);
    const [host, deep] = loadedPage("Deep")!.roots;
    const before = pageToDto("Deep");
    expect(indentBlock(deep, 0)).toBe(false);
    expect(await moveBlocksRelative([deep], host, "child")).toBe(false);
    expect(pageToDto("Deep")).toEqual(before);
  });

  it("child creation and sheet reparenting refuse a 129th outline level", () => {
    loadFeed([page("Deep", [
      ...deepDto(outlineMaxDepth()),
      { id: id(900), raw: "spare", collapsed: false, children: [] },
    ])]);
    const leaf = id(outlineMaxDepth());
    const before = pageToDto("Deep");
    expect(insertEmptyChildBlock(leaf, 0)).toBeNull();
    expect(splitBlock(leaf, 0, true, true)).toBe(false);
    expect(replaceChildOrders({ [leaf]: [id(900)] })).toBe(false);
    expect(pageToDto("Deep")).toEqual(before);
  });

  it("Backspace/Delete merge refuses to carry children past the cap (og C)", () => {
    // Two roots: a 128-level chain, then a root with one child. Backspace at the
    // start of the second root merges it into the deepest visible leaf (depth
    // 127); its child would land on a 129th level that no save can admit.
    const second = (): BlockDto => ({ id: id(900), raw: "second", collapsed: false, children: [{ id: id(901), raw: "kid", collapsed: false, children: [] }] });
    loadFeed([page("Deep", [...deepDto(outlineMaxDepth()), second()])]);
    const before = pageToDto("Deep");
    expect(mergeWithPrev(id(900))).toBe(false);
    expect(mergeWithNext(id(outlineMaxDepth()))).toBe(false);
    expect(pageToDto("Deep")).toEqual(before);

    // One level shallower, the same merge lands exactly at the cap.
    resetStore();
    loadFeed([page("Fits", [...deepDto(outlineMaxDepth() - 1), second()])]);
    expect(mergeWithPrev(id(900))).toBe(true);
    expect(doc.byId[id(901)].parent).toBe(id(outlineMaxDepth() - 1));
  });

  it("parses no outline from text past the source ceiling", () => {
    expect(parseOutline("- a\n- b".padEnd(OUTLINE_MAX_SOURCE_CHARS + 1, "x"))).toEqual([]);
    expect(parseOutline("- a\n- b")).toHaveLength(2);
  });

  it("quick capture refuses an over-deep outline instead of reporting a capture", async () => {
    vi.spyOn(backend(), "getPage").mockResolvedValue(null);
    const text = Array.from({ length: outlineMaxDepth() + 1 }, (_, level) => `${"  ".repeat(level)}- n${level}`).join("\n");
    expect(await captureToPage("Captured", text)).toBe(false);
    expect(loadedPage("Captured")?.roots.length ?? 0).toBe(0);
  });
});
