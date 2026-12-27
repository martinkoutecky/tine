import { describe, expect, it } from "vitest";
import { captureOutline, captureText, createCaptureScratchPage } from "./captureSeed";
import { generatedOutline, OUTLINES } from "./tests/captureOutlines";
import { initParser } from "./text/parse";

describe("Quick Capture scratch seed", () => {
  it("gives the first block a real id so automatic editor activation can target it", () => {
    const first = createCaptureScratchPage();
    const second = createCaptureScratchPage();

    expect(first.blocks[0].id).not.toBe("");
    expect(second.blocks[0].id).not.toBe(first.blocks[0].id);
  });

  it("holds the outline of a waiting text, with an id for each block", async () => {
    await initParser();
    const { blocks } = createCaptureScratchPage("first", "- one\n\t- two\n- three");
    expect(blocks).toMatchObject([{ id: "first", raw: "one", children: [{ raw: "two" }] }, { raw: "three", children: [] }]);
    const ids = [blocks[0].id, blocks[0].children[0].id, blocks[1].id];
    expect(new Set(ids.filter(Boolean)).size).toBe(3);
  });

  it("rejects the empty sentinel that made the first visible bullet non-editable", () => {
    expect(() => createCaptureScratchPage("")).toThrow(/must not be empty/);
  });

  it("a kept outline is read back as it was, block for block, whatever its lines look like", () => {
    for (const outline of OUTLINES) expect(captureOutline(captureText(outline))).toEqual(outline);
    for (let seed = 1; seed <= 3000; seed++) {
      const outline = generatedOutline(seed);
      expect(captureOutline(captureText(outline)), `outline ${seed}`).toEqual(outline);
    }
  });

  it("a capture that an earlier Tine kept is read with the same blocks", () => {
    expect(captureOutline("- one\n  more\n\t- two\n\t  id:: x\n- three")).toEqual([
      { raw: "one\nmore", children: [{ raw: "two\nid:: x", children: [] }] }, { raw: "three", children: [] }]);
  });
});
