import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { existsSync, readFileSync } from "node:fs";
import { afterEach, expect, it } from "vitest";
import { mergeWithNext, resetStore } from ".";
import { doc, setDoc, type Node } from "./model";
import { nextVisible, prevVisible, selectionOrder, visibleData, visibleOrder } from "./tree";

afterEach(resetStore);
function install() {
  const block = (id: string, parent: string | null = null, children: string[] = [], raw = id): Node =>
    ({ id, parent, children, raw, collapsed: id === "p", page: "A", ...blockNow() });
  setDoc({ loaded: true, feed: ["A"], pages: [{ name: "A", title: "A", kind: "page", preBlock: null,
    roots: ["a", "p", "b"], format: "md", guide: false, readOnly: false, ...pageNow() }], byId: {
    a: block("a"), p: block("p", null, ["h", "j"]), h: block("h", "p"), j: block("j", "p"),
    b: block("b", null, ["m", "k"]), k: block("k", "b"),
    m: block("m", "b", ["i", "ii"], "remark\ntine.quote:: b\ntine.date:: 2026-11-07T13:37Z"),
    i: block("i", "m"), ii: block("ii", "m"),
  } });
}

it("reveals source ancestors only for a step and leaves display order independent", () => {
  install();
  const scope = { roots: ["b", "h", "a"], navOnly: true };
  expect(selectionOrder("h", null)).toEqual(["a", "p", "b", "k"]);
  expect(nextVisible("h", scope)).toBe("a");
  expect(nextVisible("h", scope, "body")).toBe("a");
  expect(nextVisible("h", scope, "merge")).toBe("j");
  expect(mergeWithNext("h", scope)).toBe(true);
  expect(doc.byId.h.raw).toBe("hj");
  expect(doc.byId.a.raw).toBe("a");
});

it("distinguishes message bodies from annotations and the main outline", () => {
  install();
  expect(nextVisible("b", null, "merge")).toBe("k");
  expect(nextVisible("m")).toBe("i");
  expect(nextVisible("m", null, "merge")).toBeNull();
  expect(prevVisible("i", null, "body")).toBeNull();
  expect(nextVisible("i", null, "merge")).toBe("ii");
  expect(nextVisible("ii", null, "merge")).toBeNull();
});

it("keeps last feed index, first scoped position and changing getter roots", () => {
  install();
  setDoc("pages", 0, "roots", ["a", "p", "a", "b"]);
  let roots = ["a", "p", "a", "b"];
  const scope = { get roots() { return roots; } };
  expect(visibleData().index.get("a")).toBe(2);
  expect(nextVisible("a")).toBe("b");
  expect(nextVisible("a", scope)).toBe("p");
  roots = ["a", "b"];
  expect(nextVisible("a", scope)).toBe("b");
  expect(visibleOrder(scope)).toEqual(["a", "b", "m", "i", "ii", "k"]);
});

it("keeps merge order in the document owner", () => {
  const read = (file: string) => readFileSync("src/" + file, "utf8");
  expect(existsSync("src/document/bodyNavigation.ts")).toBe(false);
  const tree = read("document/tree.ts");
  expect(tree.match(/\.navOnly\b/g)).toHaveLength(1);
  expect(tree.match(/feed\.index\.get\(/g)).toHaveLength(1);
  expect(tree).not.toMatch(/\b(?:visibleNeighbor|bodyNeighbor|scopedVisibleOrder|pageVisibleOrder)\b/);
  const keys = read("editor/keyIntent.ts").split("export function indentKeyIntent")[0];
  expect(keys + read("document/edits/blocks.ts")).not.toMatch(/\.navOnly\b|\bstructural\(/);
});
