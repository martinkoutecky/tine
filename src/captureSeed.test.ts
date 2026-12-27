import { describe, expect, it } from "vitest";
import { CAPTURE_SCRATCH_NAME, captureOutline, captureText, createCaptureScratchPage } from "./captureSeed";
import { generatedOutline, OUTLINES } from "./tests/captureOutlines";
import { initParser } from "./text/parse";
import { ensurePageLoaded, forgetPage, loadedPage, node } from "./document";
import { facetsOf } from "./text";

describe("Quick Capture scratch seed", () => {
  it("gives the first block a real id so automatic editor activation can target it", () => {
    const first = createCaptureScratchPage();
    const second = createCaptureScratchPage();

    expect(first.blocks[0].id).not.toBe("");
    expect(second.blocks[0].id).not.toBe(first.blocks[0].id);
  });

  it("holds the outline of a waiting text, with an id for each block", async () => {
    await initParser();
    ensurePageLoaded(createCaptureScratchPage(undefined, "- one\n\t- two\n- three"));
    const [one, three] = loadedPage(CAPTURE_SCRATCH_NAME)!.roots, [two] = node(one).children;
    expect([one, two, three].map((id) => node(id).raw)).toEqual(["one", "two", "three"]);
    expect(new Set([one, two, three].filter(Boolean)).size).toBe(3);
    forgetPage(CAPTURE_SCRATCH_NAME);
  });

  it("a task, a heading and properties show at once in what was read back", async () => {
    await initParser();
    ensurePageLoaded(createCaptureScratchPage(undefined, "- TODO [#A] milk\n- ## Head\n- plain\n  tine.view:: table"));
    const [task, head, plain] = loadedPage(CAPTURE_SCRATCH_NAME)!.roots.map((id) => facetsOf(node(id).raw, "md"));
    expect([task.marker, task.priority, head.headingLevel, plain.properties]).toEqual(["TODO", "A", 2, [["tine.view", "table"]]]);
    forgetPage(CAPTURE_SCRATCH_NAME);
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
