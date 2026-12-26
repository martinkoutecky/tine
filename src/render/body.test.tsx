import { describe, it, expect, beforeAll, beforeEach, vi } from "vitest";
import { render } from "solid-js/web";
import { AstBody, renderBlocks, estimateBodyReserve } from "./body";
import { initParser, parseBlock } from "../text/parse";
import * as parser from "../text/parse";
import { renderedBlocks } from "../modeHooks";
import { resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import { setGraphMeta } from "../graphSession";

// AstBody gates the parse + AST→DOM build behind a "near the viewport"
// IntersectionObserver (P1 block-render virtualization). jsdom has no
// IntersectionObserver, so observeNear fires synchronously and AstBody renders
// EAGERLY — i.e. these tests exercise the no-IO degrade path, which must produce
// exactly today's output (the gate is WHEN we parse, not WHAT). The real
// deferred-placeholder / scroll behavior is a browser concern, verified in the
// Playwright harness (scripts/e2e-virtualize.mjs), not here.
beforeAll(async () => {
  await initParser();
});
beforeEach(() => { resetStore(); setGraphMeta(null); });

async function htmlOf(el: () => unknown): Promise<string> {
  const div = document.createElement("div");
  const dispose = render(() => el() as never, div);
  // Let the ref→observeNear(synchronous fire)→setNear(true) swap flush.
  await Promise.resolve();
  const out = div.innerHTML;
  dispose();
  return out;
}

describe("AstBody (no-IO degrade path)", () => {
  it("hides the planning tokens selected by the render bundle", async () => {
    const raw = "Review café\r\nSCHEDULED: <2026-11-19 Thu>\tDEADLINE: <2026-11-20 Fri> keep this";
    const body = () => <AstBody raw={raw} format="md" />;
    const html = await htmlOf(body);
    expect(html).toContain("keep this");
    expect(html).not.toContain("2026-11-19");
    expect(html).not.toContain("2026-11-20");

    const planning = vi.spyOn(parser, "renderPlanningOf").mockReturnValue([]);
    try {
      const withoutPlanning = await htmlOf(body);
      expect(withoutPlanning).toContain("2026-11-19");
      expect(withoutPlanning).toContain("2026-11-20");
      expect(withoutPlanning).toContain("keep this");
    } finally {
      planning.mockRestore();
    }
  });

  it("ignores a fenced checkbox line before the first rendered checkbox", async () => {
    const raw = "Task\n```md\n+ [ ] code\n```\n+ [ ] real";
    loadSingle({ name: "Test", kind: "page", title: "Test", pre_block: null, blocks: [{ id: "body", raw, collapsed: false, children: [] }], format: "md" });
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => AstBody({ raw, blockId: "body" }), host);
    await Promise.resolve();
    const checkboxes = host.querySelectorAll('[role="checkbox"]');
    expect(checkboxes, "checkbox rule: only the real list checkbox renders after fenced code").toHaveLength(1);
    checkboxes[0].dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(doc.byId.body.raw, "checkbox rule: toggleAstCheckbox must skip the fenced code exemplar").toBe("Task\n```md\n+ [ ] code\n```\n+ [x] real");
    dispose();
    host.remove();
  });

  it("ignores an Org source block before the first rendered checkbox", async () => {
    const raw = "* Task\n#+BEGIN_SRC md\n+ [ ] code\n#+END_SRC\n+ [ ] real";
    loadSingle({ name: "Test", kind: "page", title: "Test", pre_block: null, blocks: [{ id: "body", raw, collapsed: false, children: [] }], format: "org" });
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => AstBody({ raw, blockId: "body", format: "org" }), host);
    await Promise.resolve();
    const checkboxes = host.querySelectorAll('[role="checkbox"]');
    expect(checkboxes, "checkbox rule: Org source content is not a rendered list").toHaveLength(1);
    checkboxes[0].dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(doc.byId.body.raw, "checkbox rule: toggleAstCheckbox skips the Org source exemplar").toBe("* Task\n#+BEGIN_SRC md\n+ [ ] code\n#+END_SRC\n+ [x] real");
    dispose();
    host.remove();
  });

  it("clicking an item's checkbox never toggles a literal `[ ]` in its label (C5 L11-S1)", async () => {
    const raw = "Tasks\n+ [x] literal [ ]";
    loadSingle({ name: "Test", kind: "page", title: "Test", pre_block: null, blocks: [{ id: "body", raw, collapsed: false, children: [] }], format: "md" });
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => AstBody({ raw, blockId: "body" }), host);
    await Promise.resolve();
    const checkboxes = host.querySelectorAll('[role="checkbox"]');
    expect(checkboxes).toHaveLength(1);
    checkboxes[0].dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(doc.byId.body.raw, "only the item's own checkbox flips").toBe("Tasks\n+ [ ] literal [ ]");
    dispose();
    host.remove();
  });

  it("toggles the rendered checkbox after a fenced checkbox lookalike", async () => {
    const raw = "Task\n+ [ ] first\n```md\n+ [ ] code\n```\n+ [ ] second";
    loadSingle({ name: "Test", kind: "page", title: "Test", pre_block: null, blocks: [{ id: "body", raw, collapsed: false, children: [] }], format: "md" });
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => AstBody({ raw, blockId: "body" }), host);
    await Promise.resolve();
    const checkboxes = host.querySelectorAll('[role="checkbox"]');
    expect(checkboxes).toHaveLength(2);
    checkboxes[1].dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(doc.byId.body.raw, "checkbox rule: separate rendered list groups share the block's index").toBe("Task\n+ [ ] first\n```md\n+ [ ] code\n```\n+ [x] second");
    dispose();
    host.remove();
  });
  it("renders the parsed body, not a deferred placeholder", async () => {
    const h = await htmlOf(() => AstBody({ raw: "a **bold** b", blockId: "blk-1" }));
    expect(h).toContain("<strong");
    expect(h).not.toContain("ast-deferred");
  });

  it("output equals direct renderBlocks(parseBlock(...)) — gate is WHEN not WHAT", async () => {
    // AstBody parses the WHOLE block raw; `parseBlock` re-bullets internally (wasm
    // parse_block_json), so for property/planning-free bodies it equals a direct call.
    for (const text of ["plain text", "a **b** _c_ `d`", "| A | B |\n| --- | --- |\n| 1 | 2 |", "$$E=mc^2$$"]) {
      const viaAst = await htmlOf(() => AstBody({ raw: text, blockId: "x" }));
      const direct = await htmlOf(() => renderBlocks(parseBlock(text, false), "x", null));
      expect(viaAst).toBe(direct);
    }
  });

  it("latches the block id after it has rendered once", async () => {
    expect(renderedBlocks.has("blk-latch")).toBe(false);
    await htmlOf(() => AstBody({ raw: "hello", blockId: "blk-latch" }));
    expect(renderedBlocks.has("blk-latch")).toBe(true);
  });

  it("keeps body text around a mid-text/inline planning timestamp — audit C1", async () => {
    // lsdoc v0.2.0 makes inline SCHEDULED a Timestamp; the old filter dropped the whole
    // block, eating the text. A non-standalone planning timestamp must stay in the body.
    const mid = await htmlOf(() => AstBody({ raw: "a paragraph with SCHEDULED: <2026-07-06 Mon> inline", blockId: "c1a" }));
    expect(mid).toContain("a paragraph with");
    expect(mid).toContain("inline");
    const after = await htmlOf(() => AstBody({ raw: "just text\nSCHEDULED: <2026-07-06 Mon>\nmore text after", blockId: "c1b" }));
    expect(after).toContain("more text after");
  });

  it("still drops a STANDALONE planning line from the body (it's a date badge)", async () => {
    const h = await htmlOf(() => AstBody({ raw: "TODO ship it\nSCHEDULED: <2026-07-06 Mon>", blockId: "c1c" }));
    expect(h).toContain("ship it");
    expect(h).not.toContain("2026-07-06"); // standalone planning line → badge, not body
  });

  it("removes schedule chrome without eating a following body line (#75)", async () => {
    const h = await htmlOf(() => AstBody({
      raw: "Task\nSCHEDULED: <2026-07-13 Mon>\nnotes after the schedule",
      blockId: "issue-75-schedule-body",
    }));
    expect(h).toContain("Task");
    expect(h).toContain("notes after the schedule");
    expect(h).not.toContain("2026-07-13");
  });

  it("renders a line-leading inline-code property lookalike as code", async () => {
    const h = await htmlOf(() => AstBody({
      raw: "`tine.view:: grid`",
      blockId: "inline-code-property-lookalike",
    }));
    expect(h).toContain("<code");
    expect(h).toContain("tine.view:: grid");
    expect(h).not.toContain("block-props");
  });

  it("keeps line-leading code visible after body/properties and across a newline", async () => {
    const afterBody = await htmlOf(() => AstBody({
      raw: "body\n`tine.view:: grid`",
      blockId: "inline-code-after-body",
    }));
    expect(afterBody).toContain("body");
    expect(afterBody).toContain("<code");
    expect(afterBody).toContain("tine.view:: grid");

    const afterProperty = await htmlOf(() => AstBody({
      raw: "real:: x\n`tine.view:: grid`",
      blockId: "inline-code-after-property",
    }));
    expect(afterProperty).toContain("tine.view:: grid");

    const multiline = await htmlOf(() => AstBody({
      raw: "`a:: b\ncontinued` tail",
      blockId: "multiline-inline-code-property-lookalike",
    }));
    // Over a line end it is text with its backticks, whole and visible.
    expect(multiline).not.toContain("<code");
    expect(multiline).toContain("`a:: b");
    expect(multiline).toContain("continued` tail");
    expect(multiline).not.toContain("block-props");
  });
});

describe("estimateBodyReserve (placeholder height proxy)", () => {
  it("reserves a min-height for headings (larger when shallower)", () => {
    const h1 = estimateBodyReserve(["Title"], 1)?.["min-height"];
    const h6 = estimateBodyReserve(["Title"], 6)?.["min-height"];
    expect(h1).toBeTruthy();
    expect(h6).toBeTruthy();
    expect(parseFloat(h1 as string)).toBeGreaterThan(parseFloat(h6 as string));
  });

  it("reserves for display math and media embeds", () => {
    expect(estimateBodyReserve(["$$x^2$$"], null)?.["min-height"]).toBe("2.4em");
    expect(estimateBodyReserve(["![](a.png)"], null)?.["min-height"]).toBe("6em");
  });

  it("reserves nothing for ordinary prose / code / tables", () => {
    expect(estimateBodyReserve(["just a paragraph"], null)).toBeUndefined();
    expect(estimateBodyReserve(["```js", "x", "```"], null)).toBeUndefined();
    expect(estimateBodyReserve(["| a | b |"], null)).toBeUndefined();
  });
});
