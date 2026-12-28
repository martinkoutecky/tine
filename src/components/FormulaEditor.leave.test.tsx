// A formula or a filter is written when its box is left, whatever the way and also with a mistake in it.
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { render } from "solid-js/web";
import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { FormulaEditor } from "../sheet/FormulaEditor";
import { initParser } from "../text/parse";
import { blockProperty, endEdit, redo, resetStore, setBlockProperty, tryFreezeGraphRewrite, undo } from "../document";
import { doc, setDoc } from "../document/model";
import { sheetConfig } from "../text";
import { facetsOf } from "../text";
import { decodeFormulaExpr } from "../sheet/formula";
import { closeFormulaEditor, formulaEditor, openFormulaEditor, type FormulaEditorTarget } from "../ui";
import { clearTransientLayersForTest, dismissTopTransient } from "../actions/transientLayers";

beforeAll(() => initParser());
let dispose = () => {};
afterEach(() => { closeFormulaEditor(); dispose(); resetStore(); document.body.innerHTML = ""; clearTransientLayersForTest(); });

const FORMATS = ["md", "org"] as const;
type Format = typeof FORMATS[number];
const raw = (format: Format, ...lines: [string, string][]) => format === "md"
  ? ["Table", ...lines.map(([key, value]) => `${key}:: ${value}`)].join("\n")
  : ["Table", ":PROPERTIES:", ...lines.map(([key, value]) => `:${key}: ${value}`), ":END:"].join("\n");
const now = () => doc.byId.table.raw;

function show(text: string, format: Format, target: Partial<FormulaEditorTarget>, readOnly = false) {
  setDoc({
    byId: { table: { id: "table", raw: text, collapsed: false, parent: null, page: "Sheet", children: [], ...blockNow() } },
    pages: [{ name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots: ["table"], format, readOnly, guide: false, ...pageNow() }],
    feed: ["Sheet"], loaded: true,
  });
  dispose = render(() => <FormulaEditor />, document.body.appendChild(document.createElement("div")));
  open(target);
}
const open = (target: Partial<FormulaEditorTarget>) =>
  openFormulaEditor({ mode: "edit", ownerId: "table", x: 1, y: 1, expr: "", formulas: [], fields: ["points"], home: { kind: "block", id: "table" }, ...target });
const box = <T extends HTMLElement = HTMLTextAreaElement>(selector = ".formula-editor-textarea") => document.querySelector<T>(selector)!;
function type(text: string, into: HTMLInputElement | HTMLTextAreaElement = box()) {
  into.focus();
  into.value = text;
  into.dispatchEvent(new Event("input", { bubbles: true }));
}
const button = (name: string) => [...document.querySelectorAll<HTMLButtonElement>(".formula-editor-btn")].find((each) => each.textContent?.trim() === name)!;
const raws = () => box<HTMLButtonElement>(".formula-editor-raw-toggle").click();

const LEAVE: Record<string, () => void> = {
  "a click beside it": () => box(".formula-editor-overlay").click(),
  "Android's Back": () => { dismissTopTransient("back"); },
  Save: () => button("Save").click(),
  // The close of Tine and the switch of the graph both end every edit first.
  "the end of the graph or of Tine": () => endEdit("graph-switch"),
  "the close of its window": () => dispose(),
};

describe.each(FORMATS)("in %s", (format) => {
  it.each(Object.keys(LEAVE))("a formula with a mistake is kept by %s; one Undo brings the old one, Redo the new", (way) => {
    const before = raw(format, ["tine.formula.total", "points * 2"]);
    show(before, format, { name: "total", expr: "points * 2" });
    raws();
    type("points * (2 +");
    expect(now()).toBe(before);
    LEAVE[way]();
    expect(formulaEditor()).toBeNull();
    const after = raw(format, ["tine.formula.total", "points * (2 +"]);
    expect(now()).toBe(after);
    undo();
    expect(now()).toBe(before);
    redo();
    expect(now()).toBe(after);
  });

  it("what was kept opens again as typed, with its error", () => {
    show(raw(format, ["tine.formula.total", "points"]), format, { name: "total", expr: "points" });
    raws();
    type('"((x)" + "#tag" + (');
    LEAVE["a click beside it"]();
    open({ name: "total", expr: decodeFormulaExpr(blockProperty("table", "tine.formula.total")!) });
    expect(box().value).toBe('"((x)" + "#tag" + (');
    expect(document.querySelector(".formula-editor-error")?.textContent).toContain("Expected expression");
  });

  it.each([["Escape", () => { dismissTopTransient("escape"); }], ["Cancel", () => button("Cancel").click()]] as const)("%s writes nothing", (_way, discard) => {
    const before = raw(format, ["tine.formula.total", "points"]);
    show(before, format, { name: "total", expr: "points" });
    raws();
    type("points + 1");
    discard();
    expect(formulaEditor()).toBeNull();
    expect(now()).toBe(before);
    expect(undo()).toBe(false);
  });

  it("a box that was not changed writes nothing, also when another pane changed the formula", () => {
    const before = raw(format, ["tine.formula.total", "( (points)  )"]);
    show(before, format, { name: "total", expr: "((points)  )" });
    LEAVE.Save();
    expect(now()).toBe(before);
    open({ name: "total", expr: "((points)  )" });
    setBlockProperty("table", "tine.formula.total", "7");
    LEAVE["a click beside it"]();
    expect(now()).toBe(raw(format, ["tine.formula.total", "7"]));
  });

  it("another change to the block stands, and the text of the box stands in the formula", () => {
    show(raw(format, ["tine.formula.total", "1"]), format, { name: "total", expr: "1" });
    raws();
    type("2");
    setBlockProperty("table", "tine.formula.total", "3");
    setBlockProperty("table", "tine.view", "table");
    LEAVE["a click beside it"]();
    expect(blockProperty("table", "tine.formula.total")).toBe("2");
    expect(blockProperty("table", "tine.view")).toBe("table");
    undo();
    expect(blockProperty("table", "tine.formula.total")).toBe("3");
  });

  it("a filter with a mistake is kept, and the table reads it as typed; an emptied one is taken away", () => {
    show("Table", format, { mode: "filter" });
    type("points >");
    LEAVE["a click beside it"]();
    expect(sheetConfig(facetsOf(now(), format).properties).filter).toBe("points >");
    open({ mode: "filter", expr: "points >" });
    type("");
    LEAVE["a click beside it"]();
    expect(blockProperty("table", "tine.filter")).toBeNull();
  });

  it("an emptied formula keeps its old expression", () => {
    const before = raw(format, ["tine.formula.total", "points"]);
    show(before, format, { name: "total", expr: "points" });
    raws();
    type(" ");
    LEAVE["a click beside it"]();
    expect(now()).toBe(before);
  });

  it.each([["", "1"], ["Wrong Name", "1"], ["taken", "1"], ["good", "good"]])("a new formula named %j is written as %s", (name, as) => {
    show(raw(format, ["tine.formula.taken", "1"]), format, { mode: "add", formulas: [["taken", "1"]] });
    if (name) type(name, box<HTMLInputElement>(".formula-editor-input"));
    type("points +");
    LEAVE["a click beside it"]();
    expect(blockProperty("table", `tine.formula.${as === "1" ? "formula-1" : as}`)).toBe("points +");
    expect(blockProperty("table", "tine.formula.taken")).toBe("1");
  });

  // Every text comes back from its line as it was typed. Only a line end has no place there: the box holds none.
  it.each(["a }} b +", "x == \"abc", "x == 'a#b", "#tag +", "((a) +", "( (a", "(   (a", "'a\\#b", "x:: y +", ":END: +", "```", "{{query x", "[[a", "\\", "<!-- x", "\"a  b\" +", "- [ ] +"])("%j comes back from the file", (text) => {
    show("Table\nbody", format, { mode: "add" });
    type("ok", box<HTMLInputElement>(".formula-editor-input"));
    type(text);
    LEAVE.Save();
    const { properties } = facetsOf(now(), format);
    expect(properties).toHaveLength(1);
    expect(decodeFormulaExpr(properties[0][1])).toBe(text);
    expect(now()).toContain("body");
  });
});

it("a new formula without an expression is not made", () => {
  show("Table", "md", { mode: "add" });
  type("named", box<HTMLInputElement>(".formula-editor-input"));
  LEAVE["a click beside it"]();
  expect(now()).toBe("Table");
});

it("a line end in the box is a space, and the caret stays", () => {
  show("Table", "md", { mode: "add" });
  box().value = "1 +\n2";
  box().setSelectionRange(4, 4);
  box().dispatchEvent(new Event("input", { bubbles: true }));
  expect(box().value).toBe("1 + 2");
  expect(box().selectionStart).toBe(4);
});

it("what the raw boxes of the builder hold goes with the formula, also two with a mistake", () => {
  show("Table", "md", { name: "total", expr: 'if((a + b) * c, "x", (d + e) * f)' });
  raws(); raws();
  const [first, second] = document.querySelectorAll<HTMLInputElement>(".formula-builder-raw-inline");
  type("a +", first);
  type("d *", second);
  LEAVE["Android's Back"]();
  expect(blockProperty("table", "tine.formula.total")).toBe('if(a +, "x", d *)');
});

it("while pages are renamed the box stays open and says why; then it is written", () => {
  show("Table", "md", { name: "total", expr: "1" });
  raws();
  type("2");
  const thaw = tryFreezeGraphRewrite()!;
  LEAVE["a click beside it"]();
  expect(box().value).toBe("2");
  expect(document.querySelector("[role=alert]")?.textContent).toContain("still in this box");
  thaw();
  LEAVE["a click beside it"]();
  expect(blockProperty("table", "tine.formula.total")).toBe("2");
});

it.each(["if(isEmpty(a),1,2)", "if(isEmpty(status),'todo',status)"])("a part of %s that is entered, or changed and changed back, writes nothing over the formula of the page", (expr) => {
  const before = raw("md", ["tine.formula.total", expr]);
  for (const touch of [() => {}, (part: HTMLInputElement) => { const was = part.value; type("b", part); part.blur(); type(was, box<HTMLInputElement>(".formula-builder-raw-inline")); }]) {
    show(before, "md", { name: "total", expr });
    const part = box<HTMLInputElement>(".formula-builder-raw-inline");
    part.focus();
    touch(part);
    box(".formula-builder-raw-inline").focus();
    box(".formula-builder-raw-inline").blur();
    LEAVE["a click beside it"]();
    expect(now()).toBe(before);
    // Nor over what another pane made of it meanwhile.
    open({ name: "total", expr });
    box(".formula-builder-raw-inline").focus();
    box(".formula-builder-raw-inline").blur();
    setBlockProperty("table", "tine.formula.total", "7");
    LEAVE["a click beside it"]();
    expect(blockProperty("table", "tine.formula.total")).toBe("7");
    dispose();
  }
});

it("Tine put aside, or the editor of a block closed, does not leave the box: a new formula keeps its name and text", () => {
  show("Table", "md", { mode: "add" });
  type("named", box<HTMLInputElement>(".formula-editor-input"));
  for (const reason of ["background", "blur", "external-reload"] as const) endEdit(reason);
  type("points +");
  endEdit("background");
  expect(box<HTMLInputElement>(".formula-editor-input").value).toBe("named");
  expect(box().value).toBe("points +");
  expect(now()).toBe("Table");
  LEAVE["a click beside it"]();
  expect(blockProperty("table", "tine.formula.named")).toBe("points +");
});
