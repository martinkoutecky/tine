// @vitest-environment jsdom
import { pageTarget } from "../routeTypes";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { insertOutlineAfter, isDirty, node, resetStore } from "../document";
import { writeCollapsed } from "../document/edits/properties";
import { loadSingle } from "../document/workingSet";
import { initParser } from "../render/parse";
import { createPaneRouter } from "./router";

beforeAll(() => initParser());
afterEach(() => {
  resetStore();
  vi.useRealTimers();
});

const cases = (["md", "org"] as const).flatMap(format =>
  ["\n", "\r\n"].map(nl => ({ format, nl, ending: nl === "\n" ? "LF" : "CRLF" })),
);

function load(raw: string, format: "md" | "org", collapsed: boolean) {
  loadSingle({ name: "Fold", title: "Fold", kind: "page", format, pre_block: null, blocks: [{
    id: "parent", raw, collapsed, children: [{ id: "child", raw: "Child", collapsed: false, children: [] }],
  }] });
}

it.each(cases)("opening a child preserves authored fold lookalikes in $format $ending", ({ format, nl }) => {
  const head = format === "md" ? ["Parent", "collapsed:: Keep this", "> quote"]
    : ["Parent", ":PROPERTIES:", ":collapsed: Keep this"];
  const fold = format === "md" ? "collapsed:: true" : ":collapsed: true";
  const tail = format === "md" ? [] : [":END:", "#+collapsed: Keep this too"];
  load([...head, fold, ...tail].join(nl), format, true);
  const router = createPaneRouter("fold-reveal");
  vi.useFakeTimers();
  router.openPageAtBlock(pageTarget({ name: "Fold", pageKind: "page", block: "child" }));
  vi.advanceTimersByTime(60);

  expect(isDirty("Fold")).toBe(true);
  expect(node("parent").collapsed).toBe(false);
  expect(node("parent").raw).toBe([...head, ...tail].join(nl));
  expect(node("child").raw).toBe("Child");
});

it.each(cases)("an explicit collapse survives a fresh parse in $format $ending", ({ format, nl }) => {
  const base = ["Parent", ":PROPERTIES:", format === "md" ? ":collapsed: Keep this" : ":owner: Ada", ":END:"];
  if (format === "org") base.push("#+collapsed: Keep this");
  load(base.join(nl), format, false);

  writeCollapsed("parent", true, true);
  const saved = node("parent").raw;
  const inserted = insertOutlineAfter("parent", [{ raw: saved, children: [] }]);
  expect(node(inserted!).collapsed).toBe(true);
  const fold = format === "md" ? "collapsed:: true" : ":collapsed: true";
  expect(saved.split(nl).filter(line => line !== fold).join(nl)).toBe(base.join(nl));
});
