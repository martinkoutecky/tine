// A command happens whole or not at all: a write refused inside it, by a block's text or by the outline, puts every
// page back and tells the user once, also from a command inside a command.
import { afterEach, beforeAll, beforeEach, describe, expect, it } from "vitest";
import { setGraphMeta } from "../graphSession";
import { convertPipeTableToGrid } from "../sheet/conversions";
import { initParser } from "../text/parse";
import { setToasts, toasts } from "../toasts";
import { changeTitle, deleteBlock, insertEmptyChildBlock, insertOutlineAfter, replaceChildOrders, resetStore, setBlockProperty, setPageProperty, setRaw, setSchedule, undo, undoTopTag, withUndoUnit } from "./index";
import { doc } from "./model";
import { loadSingle } from "./workingSet";

beforeAll(() => initParser());
const block = (id: string, raw: string) => ({ id, raw, collapsed: false, children: [] });
beforeEach(() => {
  resetStore();
  setToasts([]);
  loadSingle({ name: "A", kind: "page", title: "A", pre_block: null, blocks: [block("a1", "one"), block("a2", "two")] });
  loadSingle({ name: "B", kind: "page", title: "B", pre_block: null, blocks: [block("b1", "other")] });
  loadSingle({ name: "R", kind: "page", title: "R", pre_block: null, read_only: true, blocks: [block("r1", "| a |\n|---|\n| b |")] });
});
afterEach(() => { resetStore(); setGraphMeta(null); });
const state = () => JSON.parse(JSON.stringify({ byId: doc.byId, pages: doc.pages }));
const told = () => toasts().map((toast) => toast.message);

/** Runs a command over page A (and B) whose first step is written, and its last refused. */
function refused(last: () => unknown, pages = ["A"]) {
  setRaw("a2", "typed before");
  const before = state(), step = undoTopTag();
  let after = false;
  const result = withUndoUnit("command", pages, () => { setRaw("a1", "written"); insertEmptyChildBlock("a1", 0); last(); after = true; return true; });
  expect(result).toBeUndefined();
  expect(after).toBe(false);
  expect(state()).toEqual(before);
  expect(told()).toEqual([expect.stringMatching(/^Nothing was changed: /)]);
  expect(undoTopTag()).toBe(step);
  undo();
  expect(doc.byId.a2.raw).toBe("two");
}

describe("a refused write ends the command", () => {
  const steps: Record<string, () => unknown> = {
    "text": () => setRaw("b1", "x"), "title": () => changeTitle("b1", { heading: 1 }), "property": () => setBlockProperty("b1", "k", "v"),
    "properties of several": () => setBlockProperty(["a2", "b1"], "k", "v"), "date": () => setSchedule("b1", "deadline", { y: 2026, m: 0, d: 1 }),
    "page property": () => setPageProperty("B", "k", "v"), "insert": () => insertOutlineAfter("b1", [{ raw: "x", children: [] }]),
    "child": () => insertEmptyChildBlock("b1", 0), "delete": () => deleteBlock("b1"), "order": () => replaceChildOrders({ b1: ["a2"] }),
  };
  it.each(Object.entries(steps))("on a page it did not name: %s", (_, step) => refused(step));
  it("on a block that is gone", () => refused(() => setRaw("nothing", "x")));
  it("by the outline", () => refused(() => replaceChildOrders({ a2: ["a2"] })));
  it("a cut whose paste is refused", () => refused(() => { deleteBlock("a2"); insertOutlineAfter("r1", [{ raw: "two", children: [] }]); }));
  it("a command inside the command", () => refused(() => withUndoUnit("inner", ["A"], () => { setRaw("a2", "inner"); setRaw("b1", "x"); })));
  it("a command inside it that names another page", () => refused(() => withUndoUnit("inner", ["B"], () => setRaw("b1", "x"))));
  it("a command inside it that answers false", () => refused(() => withUndoUnit("inner", ["A"], () => { setRaw("a2", "inner"); return false; })));
});

it("a command over a page that cannot be edited does nothing and says so", () => {
  const before = state();
  expect(withUndoUnit("move", ["A", "R"], () => { setRaw("a1", "x"); return true; })).toBeUndefined();
  expect(state()).toEqual(before);
  expect(told()).toEqual(["Nothing was changed: “R” cannot be edited right now."]);
  setToasts([]);
  expect(convertPipeTableToGrid("r1")).toBe(false);
  expect(state()).toEqual(before);
});

it("other errors are the caller's, after everything is put back; outside a command a refusal is an answer", () => {
  const before = state();
  expect(() => withUndoUnit("command", ["A"], () => { setRaw("a1", "x"); throw new Error("mine"); })).toThrow("mine");
  expect(state()).toEqual(before);
  expect(setBlockProperty("r1", "k", "v")).toBe(false);
  expect(insertEmptyChildBlock("r1", 0)).toBeNull();
  expect(withUndoUnit("command", ["A", "B"], () => { setRaw("a1", "x"); setRaw("b1", "y"); return "done"; })).toBe("done");
  undo();
  expect(state()).toEqual(before);
});
