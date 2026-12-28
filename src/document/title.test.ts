// A block's title is found and changed in one place (Edit::Title behind `changeTitle`): every way in gives the same
// file, what already is as asked stays byte for byte, and nothing outside the title changes.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { cycleSelectionTasks, selectBlock, setSelectionHeading } from "../actions";
import { editorCommandTable, type EditorCommandTarget } from "../editor/editorCommands";
import { editorCompletions, type CompletionAdapter } from "../editor/editorCompletions";
import { caretThroughTitle } from "../editor/caretThroughRewrite";
import { editorCommit } from "../editor/commitExit";
import { graphMeta, setGraphMeta } from "../graphSession";
import { toggleBlockCheckbox, toggleBlockMarkerLabel } from "../render/blockParts";
import { cycleField, writeField, writeTagDelta } from "../sheet/fields";
import { setWorkflow } from "../taskWorkflow";
import { initParser } from "../text/parse";
import type { Format, GraphMeta } from "../types";
import { changeTitle, resetStore, setRaw, undo } from "./index";
import { doc } from "./model";
import { loadSingle } from "./workingSet";

const DAY = "SCHEDULED: <2026-07-10 Fri>", CODE = "```js\nx\n```";
const clock = (on: boolean) => setGraphMeta({ enable_timetracking: on, logbook_with_second_support: true } as GraphMeta);

beforeAll(() => initParser());
beforeEach(() => { clock(false); setWorkflow("todo"); });
afterEach(() => { resetStore(); setGraphMeta(null); setWorkflow("now"); vi.useRealTimers(); });

function load(raws: string[], format: Format = "md") {
  resetStore();
  loadSingle({ name: "P", kind: "page", title: "P", pre_block: null, format, blocks: raws.map((raw, i) => ({ id: `b${i}`, raw, collapsed: false, children: [] })) });
}
const raw = (id = "b1") => doc.byId[id].raw;

/** An editor on b1 whose text is the block's. */
function command(id: string, start = 0) {
  const target: EditorCommandTarget = {
    id: "b1", surface: "main", scope: null, cell: null, embedExit: null, collapse: null, capture: false,
    format: () => "md", calc: () => false, code: () => false, ready: () => true, current: () => true,
    element: () => document.createElement("div"), text: () => raw(), selection: () => ({ start, end: start, direction: "none" }),
    commit: (text) => { if (text !== raw()) setRaw("b1", text); }, edit: (edit) => { if (edit.text !== raw()) setRaw("b1", edit.text); },
    splice() {}, softNewline() {}, closeCompletion() {}, atEdge: () => false, restoreMoved: () => () => {},
  };
  editorCommandTable(target)[id]();
}
/** A command of the slash menu, typed at the end of b1's title line or, without one, of its text. */
function slash(action: string, taskMarker?: string) {
  const at = raw().length;
  let text = `${raw()}${raw() && !raw().endsWith("\n") ? " " : ""}/`, caret = text.length;
  const typed = caret - 1 - at;
  const store = (next: string, to: number) => { text = next; caret = to; if (next !== raw()) setRaw("b1", next); };
  const done: number[] = [];
  const completion = editorCompletions({
    id: "b1", format: () => "md", current: () => true, composing: () => false, suppressTriggers: () => false,
    text: () => text, selection: () => [caret, caret], caret: () => caret, rawBeforeCommit: () => raw(), visible: () => raw(),
    stageDelete: () => { throw new Error("unused"); }, apply: (next, to) => { store(next, to); done.push(to); }, replace: store,
    afterEdit: (run) => run(), languagePicker() {}, closed() {}, element: () => document.createElement("div"), openJournal() {}, assets: {} as CompletionAdapter["assets"],
  });
  completion.refresh();
  completion.selectAc({ label: action, action, taskMarker } as unknown as Parameters<typeof completion.selectAc>[0]);
  return { caret, text: raw(), typed };
}

describe("every way in gives the same file", () => {
  const texts: [string, string, string, string][] = [
    // text, heading 2, state TODO, priority A
    ["Text", "## Text", "TODO Text", "[#A] Text"],
    ["id:: u", "## \nid:: u", "TODO \nid:: u", "[#A] \nid:: u"],
    ["id:: u\nText", "## Text\nid:: u", "TODO Text\nid:: u", "[#A] Text\nid:: u"],
    ["Text\nid:: u", "## Text\nid:: u", "TODO Text\nid:: u", "[#A] Text\nid:: u"],
    ["\nid:: u", "## \nid:: u", "TODO \nid:: u", "[#A] \nid:: u"],
    [`${DAY}\nText\nmore`, `## Text\n${DAY}\nmore`, `TODO Text\n${DAY}\nmore`, `[#A] Text\n${DAY}\nmore`],
    ["\nText", "## Text", "TODO Text", "[#A] Text"],
    ["## Text", "## Text", "## TODO Text", "## [#A] Text"],
    ["# [#B] Text", "## [#B] Text", "# TODO [#B] Text", "# [#A] Text"],
    ["#tag Text", "## #tag Text", "TODO #tag Text", "[#A] #tag Text"],
    ["[#B] id:: u\nText", "## [#B] id:: u\nText", "TODO [#B] id:: u\nText", "[#A] id:: u\nText"],
    [`${DAY} Text`, `## Text\n${DAY}`, `TODO Text\n${DAY}`, `[#A] Text\n${DAY}`],
    [CODE, CODE, CODE, CODE],
  ];
  it.each(texts)("%j", (text, heading, state, priority) => {
    const via = (run: () => unknown) => { load(["first", text]); run(); return raw(); };
    expect(via(() => changeTitle("b1", { heading: 2 }))).toBe(heading);
    expect(via(() => { selectBlock("b1"); setSelectionHeading("b1", 2); })).toBe(heading);
    expect(via(() => changeTitle("b1", { marker: "TODO" }))).toBe(state);
    expect(via(() => { selectBlock("b1"); cycleSelectionTasks(); })).toBe(state);
    expect(via(() => command("editor/cycle-todo"))).toBe(state);
    expect(via(() => writeField("b1", "state", "TODO"))).toBe(state);
    expect(via(() => cycleField("b1", "state"))).toBe(state);
    expect(via(() => changeTitle("b1", { priority: "A" }))).toBe(priority);
    expect(via(() => writeField("b1", "priority", "A"))).toBe(priority);
  });

  it("the slash menu too, and one Undo takes the whole command back", () => {
    for (const [action, marker, want] of [["heading-2", undefined, "## Text "], ["task-marker", "TODO", "TODO Text "], ["priority-a", undefined, "[#A] Text "]] as const) {
      load(["first", "Text"]);
      expect(slash(action, marker)).toMatchObject({ text: want, caret: want.length });
      undo();
      expect(raw()).toBe("Text");
    }
    load(["first", "id:: u\nText"]);
    slash("task-marker", "TODO");
    expect(raw()).toBe("TODO Text \nid:: u");
  });

  it("an Org heading stays a property, and its state and priority are in the title", () => {
    load(["first", "Text"], "org");
    changeTitle("b1", { heading: 2, marker: "TODO", priority: "A" });
    expect(raw()).toBe("TODO [#A] Text\n:PROPERTIES:\n:heading: 2\n:END:");
    changeTitle("b1", { heading: null, marker: null, priority: null });
    expect(raw()).toBe("Text");
  });

  it("what already is as asked keeps every byte and is no step", () => {
    load(["first", "  TODO   [#A]  x \nid:: u"]);
    setRaw("b0", "typed");
    changeTitle("b1", { marker: "TODO", priority: "A" });
    writeField("b1", "state", "TODO");
    expect(raw()).toBe("  TODO   [#A]  x \nid:: u");
    undo();
    expect(raw("b0")).toBe("first");
  });
});

it("code and the page's properties are left alone, and the others in a selection go on", () => {
  load(["alias:: p", "Text", CODE]);
  changeTitle(["b0", "b1", "b2"], { marker: "TODO" });
  expect([raw("b0"), raw("b1"), raw("b2")]).toEqual(["alias:: p", "TODO Text", CODE]);
  undo();
  expect(raw("b1")).toBe("Text");
});

it("a command on several blocks changes none when one of them cannot be edited", () => {
  load(["one", "two"]);
  loadSingle({ name: "R", kind: "page", title: "R", pre_block: null, read_only: true, blocks: [{ id: "r", raw: "ro", collapsed: false, children: [] }] });
  expect(changeTitle(["b0", "r", "b1"], { heading: 1 })).toBe(false);
  expect([raw("b0"), raw("r"), raw("b1")]).toEqual(["one", "ro", "two"]);
});

describe("a tag goes to the end of the title", () => {
  it.each([
    ["Text\nid:: u", "Text #x\nid:: u"],
    ["id:: u", "#x\nid:: u"],
    ["id:: u\nText", "Text #x\nid:: u"],
    [DAY, `#x\n${DAY}`],
    ["", "#x"],
    ["TODO [#A] Text", "TODO [#A] Text #x"],
  ])("a card dropped on a tag column: %j", (text, want) => {
    load(["first", text]);
    expect(writeTagDelta("b1", { add: "x" })).toBe(true);
    expect(raw()).toBe(want);
    expect(writeTagDelta("b1", { add: "y", remove: "x" })).toBe(true);
    expect(raw()).toBe(want.replace("#x", "#y"));
    undo(); undo();
    expect(raw()).toBe(text);
  });
  it("a tag that is there is not written twice", () => {
    load(["Text", "Text"]);
    setRaw("b0", "Text #x");
    setRaw("b1", "id:: u\nText #x");
    expect([writeTagDelta("b0", { add: "x" }), writeTagDelta("b1", { add: "x" })]).toEqual([true, true]);
    expect([raw("b0"), raw()]).toEqual(["Text #x", "Text #x\nid:: u"]);
  });
  it("refuses on code, on the page's properties and in Org, changing nothing", () => {
    load(["alias:: p", CODE]);
    expect([writeTagDelta("b0", { add: "x" }), writeTagDelta("b1", { add: "x" })]).toEqual([false, false]);
    expect([raw("b0"), raw()]).toEqual(["alias:: p", CODE]);
    load(["first", "Text"], "org");
    expect(writeTagDelta("b1", { add: "x" })).toBe(false);
    expect(raw()).toBe("Text");
  });
});

describe("clock and repeat, whichever way in", () => {
  const start = "2026-07-01 Wed 09:00:00", now = "2026-07-01 Wed 10:00:00";
  beforeEach(() => { clock(true); vi.useFakeTimers({ toFake: ["Date"], now: new Date(2026, 6, 1, 10) }); expect(graphMeta()).toBeTruthy(); });
  const ways: Record<string, () => unknown> = {
    "the checkbox": () => toggleBlockCheckbox("b1"), "the state key": () => command("editor/cycle-todo"),
    "a selection": () => { selectBlock("b1"); cycleSelectionTasks(); }, "the slash menu": () => slash("task-marker", "DONE"),
    "a table cell": () => cycleField("b1", "state"), "a board column": () => writeField("b1", "state", "DONE"),
  };
  it.each(Object.entries(ways))("%s closes the clock once", (_, run) => {
    load(["first", `DOING Text\n:LOGBOOK:\nCLOCK: [${start}]\n:END:`]);
    run();
    expect(raw().match(/CLOCK/g)).toHaveLength(1);
    expect(raw()).toContain(`CLOCK: [${start}]--[${now}] =>  01:00:00`);
    expect(raw()).toMatch(/^DONE Text/);
  });
  it.each(Object.entries(ways))("%s moves a repeating task on", (_, run) => {
    load(["first", "DOING Text\nSCHEDULED: <2026-07-01 Wed +1w>"]);
    run();
    expect(raw()).toMatch(/^TODO Text ?\nSCHEDULED: <2026-07-08 Wed \+1w>/);
  });
  it("a label starts the clock; a heading, a priority and a tag do not touch it", () => {
    load(["first", "TODO Text"]);
    toggleBlockMarkerLabel("b1");
    const doing = `DOING Text\n:LOGBOOK:\nCLOCK: [${now}]\n:END:`;
    expect(raw()).toBe(doing);
    changeTitle("b1", { heading: 1, priority: "B", tag: "#x" });
    expect(raw()).toBe(doing.replace("DOING Text", "# DOING [#B] Text #x"));
  });
});

it("a state typed again after a command took it away starts the clock", () => {
  clock(true);
  load(["first", "TODO Text"]);
  changeTitle("b1", { marker: "DOING" });
  const text = () => raw().split("\n:LOGBOOK:")[0], history = () => raw().slice(text().length + 1);
  const editor = editorCommit({
    id: "b1", binding: { node: () => doc.byId.b1, shownNode: doc.byId.b1, current: () => true, writable: () => true } as unknown as Parameters<typeof editorCommit>[0]["binding"],
    format: () => "md", session: { join: (body: string, rows: string) => rows ? `${body}\n${rows}` : body } as unknown as Parameters<typeof editorCommit>[0]["session"],
    hidden: history, hide: () => ({}) as ReturnType<Parameters<typeof editorCommit>[0]["hide"]>, visible: text, shown: text, calc: () => false,
    code: { join: () => null }, element: () => undefined, buffer: text, write: (apply) => apply(),
  });
  changeTitle("b1", { marker: "DONE" });
  changeTitle("b1", { marker: null });
  editor.commit("DOIN Text");
  editor.commit("DOING Text");
  expect(raw().match(/CLOCK/g)).toHaveLength(2);
});

it("the caret stays at its place in the text", () => {
  const at = (before: string, after: string) => { const c = before.indexOf("|"); const n = caretThroughTitle(before.replace("|", ""), after, c); return `${after.slice(0, n)}|${after.slice(n)}`; };
  expect(at("Te|xt\nmore", "TODO Text\nmore")).toBe("TODO Te|xt\nmore");
  expect(at("a:: b\nTe|xt", "TODO Text\na:: b")).toBe("TODO Te|xt\na:: b");
  expect(at("Text\nmo|re", "TODO Text\nmore")).toBe("TODO Text\nmo|re");
  expect(at("a:: |b\nText", "TODO Text\na:: b")).toBe("TODO Text\na:: |b");
  expect(at("|", "TODO ")).toBe("TODO |");
  expect(at("DONE Text|", "Text")).toBe("Text|");
});
