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
import { flatten } from "../sheet/restructure";
import { setWorkflow } from "../taskWorkflow";
import { BUILTIN_HIDE } from "../text";
import { initParser } from "../text/parse";
import type { Format, GraphMeta } from "../types";
import { changeTitle, ensureBlockId, propertyEditorSession, resetStore, setBlockProperty, setRaw, undo } from "./index";
import { doc } from "./model";
import { loadSingle } from "./workingSet";

const DAY = "SCHEDULED: <2026-07-10 Fri>", CODE = "```js\nx\n```";
const clock = (on: boolean) => setGraphMeta({ enable_timetracking: on, logbook_with_second_support: true } as GraphMeta);

beforeAll(() => initParser());
beforeEach(() => { clock(false); setWorkflow("todo"); });
afterEach(() => { resetStore(); setGraphMeta(null); setWorkflow("now"); vi.useRealTimers(); });

let format: Format = "md";
function load(raws: string[], as: Format = "md") {
  resetStore();
  format = as;
  loadSingle({ name: "P", kind: "page", title: "P", pre_block: null, format, blocks: raws.map((raw, i) => ({ id: `b${i}`, raw, collapsed: false, children: [] })) });
}
const raw = (id = "b1") => doc.byId[id].raw;

/** The editors' own store path on b1, without an engine. */
function editing() {
  const session = propertyEditorSession(), parts = () => session.split(raw(), BUILTIN_HIDE, format), visible = () => parts().visible;
  const binding = { node: () => doc.byId.b1, shownNode: doc.byId.b1, current: () => true, writable: () => true } as unknown as Parameters<typeof editorCommit>[0]["binding"];
  return { visible, ...editorCommit({ id: "b1", binding, format: () => format, session, hidden: () => parts().hidden, hide: () => BUILTIN_HIDE,
    visible, shown: visible, calc: () => false, code: { join: () => null }, element: () => undefined, buffer: visible, write: (apply) => apply() }) };
}
/** An editor on b1 whose text is the block's; answers where its caret goes. */
function command(id: string, start = 0) {
  const editor = editing();
  let caret = start;
  const target: EditorCommandTarget = {
    id: "b1", surface: "main", scope: null, cell: null, embedExit: null, collapse: null, capture: false,
    format: () => format, calc: () => false, code: () => false, ready: () => true, current: () => true,
    element: () => document.createElement("div"), text: editor.visible, selection: () => ({ start, end: start, direction: "none" }),
    commit: editor.commit, retitle: editor.retitle, edit: (edit) => { editor.commit(edit.text); caret = edit.start; },
    splice() {}, softNewline() {}, closeCompletion() {}, atEdge: () => false, restoreMoved: () => () => {},
  };
  editorCommandTable(target)[id]();
  return caret;
}
/** A command of the slash menu, typed at the end of b1's text, or over its first word (then the trigger is stored first). */
function slash(action: string, taskMarker?: string, over = false) {
  const editor = editing(), shown = editor.visible();
  let text = over ? shown.replace(/^\S+/, "/done") : `${shown}${shown && !shown.endsWith("\n") ? " " : ""}/`, caret = over ? 5 : text.length;
  if (over) editor.commit(text);
  const store = (next: string, to: number) => { text = next; caret = to; editor.commit(next); };
  const completion = editorCompletions({
    id: "b1", format: () => format, current: () => true, composing: () => false, suppressTriggers: () => false,
    text: () => text, selection: () => [caret, caret], caret: () => caret, rawBeforeCommit: () => raw(), retitle: editor.retitle,
    stageDelete: () => { throw new Error("unused"); }, apply: store, replace: store,
    afterEdit: (run) => run(), languagePicker() {}, closed() {}, element: () => document.createElement("div"), openJournal() {}, assets: {} as CompletionAdapter["assets"],
  });
  completion.refresh();
  completion.selectAc({ label: action, action, taskMarker } as unknown as Parameters<typeof completion.selectAc>[0]);
  return { caret, text: raw() };
}

describe("every way in gives the same file", () => {
  const texts: [string, string, string, string][] = [
    // text, heading 2, state TODO, priority A
    ["Text", "## Text", "TODO Text", "[#A] Text"],
    ["id:: u", "## \nid:: u", "TODO \nid:: u", "[#A] \nid:: u"],
    ["id:: u\nText", "## Text\nid:: u", "TODO Text\nid:: u", "[#A] Text\nid:: u"],
    ["Text\nid:: u", "## Text\nid:: u", "TODO Text\nid:: u", "[#A] Text\nid:: u"],
    ["\nid:: u", "## \nid:: u", "TODO \nid:: u", "[#A] \nid:: u"],
    [`${DAY}\nText\nmore`, `## ${DAY}\nText\nmore`, `TODO ${DAY}\nText\nmore`, `[#A] ${DAY}\nText\nmore`],
    [`\n${DAY}\nText\nmore`, `## Text\n${DAY}\nmore`, `TODO Text\n${DAY}\nmore`, `[#A] Text\n${DAY}\nmore`],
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
    [`\n${DAY}`, `#x\n${DAY}`],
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
  const editor = editing();
  changeTitle("b1", { marker: "DONE" });
  changeTitle("b1", { marker: null });
  editor.commit("DOIN Text");
  editor.commit("DOING Text");
  expect(raw().match(/CLOCK/g)).toHaveLength(2);
});

it("the caret stays at its place in the text", () => {
  const at = (before: string, after: string) => { const c = before.indexOf("|"); const n = caretThroughTitle(before.replace("|", ""), after, c, "md"); return `${after.slice(0, n)}|${after.slice(n)}`; };
  expect(at("Te|xt\nmore", "TODO Text\nmore")).toBe("TODO Te|xt\nmore");
  expect(at("a:: b\nTe|xt", "TODO Text\na:: b")).toBe("TODO Te|xt\na:: b");
  expect(at("Text\nmo|re", "TODO Text\nmore")).toBe("TODO Text\nmo|re");
  expect(at("a:: |b\nText", "TODO Text\na:: b")).toBe("TODO Text\na:: |b");
  expect(at("|", "TODO ")).toBe("TODO |");
  expect(at("DONE Text|", "Text")).toBe("Text|");
  expect(at("id:: u\nEx ``a\nb|``\nmore", "TODO Ex ``a\nb``\nid:: u\nmore")).toBe("TODO Ex ``a\nb|``\nid:: u\nmore");
  expect(at("Text\nmore Text|", "TODO Text\nmore Text")).toBe("TODO Text\nmore Text|");
  expect(at("\n\nText\nsa|me\nsame", "TODO Text\nsame\nsame")).toBe("TODO Text\nsa|me\nsame");
  expect(at(`\n${DAY}|\nText`, `TODO Text\n${DAY}`)).toBe(`TODO Text\n${DAY}|`);
  expect(at(`${DAY}|\nText`, `TODO ${DAY}\nText`)).toBe(`TODO ${DAY}|\nText`);
});

it("a mark set on an empty block leaves its space, so that what is typed next is its title", () => {
  for (const [run, want] of [[() => command("editor/cycle-todo"), "TODO "], [() => slash("priority-a").caret, "[#A] "], [() => slash("task-marker", "DOING").caret, "DOING "]] as const) {
    load(["first", ""]);
    expect([run(), raw()]).toEqual([want.length, want]);
  }
});

it("a caret at the end of a date stays there when the task moves on", () => {
  const line = "SCHEDULED: <2026-07-01 Wed +1w>", deadline = "DEADLINE: <2026-07-02 Thu +1w>";
  load(["first", `DOING Text\n${line}\n${deadline}`]);
  const at = command("editor/cycle-todo", `DOING Text\n${line}`.length);
  expect(raw().slice(0, at)).toBe("TODO Text\nSCHEDULED: <2026-07-08 Wed +1w>");
});

it("a repeating task that moves on changes only the dates that repeat", () => {
  const other = "SCHEDULED: <2026-08-01 Sat>";
  load(["first", `TODO Text\nSCHEDULED: <2026-07-01 Wed +1w>\n${other}\nSCHEDULED: <2026-07-03 Fri +1w>`]);
  changeTitle("b1", { marker: "DONE" });
  expect(raw()).toBe(`TODO Text\nSCHEDULED: <2026-07-08 Wed +1w>\n${other}\nSCHEDULED: <2026-07-10 Fri +1w>`);
});

describe("the dates a block shows as chips all move on, each in its place", () => {
  const day = (first: number, week: number) => String(first + 7 * week).padStart(2, "0");
  const S = (w: number) => `SCHEDULED: <2026-07-${day(1, w)} Wed +1w>`, D = (w: number) => `DEADLINE: <2026-07-${day(2, w)} Thu 09:00 +1w>`;
  const third = (w: number) => `SCHEDULED: <2026-07-${day(3, w)} Fri +1w>`, once = "DEADLINE: <2026-08-01 Sat>";
  // The text below the state after `w` completions.
  const texts: Record<string, (w: number) => string> = {
    "two on a line": (w) => `Text\n${S(w)} ${D(w)}\nmore`,
    "two, the deadline first": (w) => `Text\n${D(w)} ${S(w)}\nmore`,
    "three, spaced apart": (w) => `Text\n${S(w)}  ${D(w)}\t${third(w)}\nmore`,
    "three, the other way round": (w) => `Text\n${third(w)} ${D(w)} ${S(w)}\nmore`,
    "one without a repeat behind": (w) => `Text\n${S(w)} ${once}\nmore`,
    "one without a repeat in front": (w) => `Text\n${once} ${S(w)}\nmore`,
    "one without a repeat between": (w) => `Text\n${S(w)} ${once} ${third(w)}\nmore`,
    "text behind them": (w) => `Text\n${S(w)} ${D(w)} call é Bob\nmore`,
    "words between, so the second is no chip": (w) => `Text\n${S(w)} then ${D(0)}\nmore`,
    "a date in the title": (w) => `Text ${S(0)} ${D(0)}\n${D(w)} ${S(w)}\nmore`,
    "two lines": (w) => `é\n${S(w)} ${D(w)}\n${third(w)}\nmore`,
  };
  const ways: Record<string, () => unknown> = {
    "the checkbox": () => toggleBlockCheckbox("b1"), "the slash menu": () => slash("task-marker", "DONE"), "a board column": () => writeField("b1", "state", "DONE"),
    // TODO, DOING, done
    "the state key": () => { command("editor/cycle-todo"); command("editor/cycle-todo"); },
  };
  describe.each(["md", "org"] as const)("%s", (as) => describe.each(Object.entries(ways))("%s", (_, complete) => {
    it.each(Object.entries(texts))("%s", (_, text) => {
      load(["first", `TODO ${text(0)}`], as);
      for (const week of [1, 2, 3]) {
        complete();
        // The slash menu leaves the space its command was typed behind.
        expect(raw().trimEnd()).toBe(`TODO ${text(week)}`);
      }
    });
  }));
});

it("only an open task moves on: DONE on a block without a state is written as it is", () => {
  const text = "Text\nSCHEDULED: <2026-07-01 Wed +1w>";
  load(["first", text]);
  changeTitle("b1", { marker: "DONE" });
  expect(raw()).toBe(`DONE ${text}`);
});

it("a state chosen in the slash menu over the word DOING closes its clock, in one step", () => {
  clock(true);
  load(["first", "TODO Text"]);
  changeTitle("b1", { marker: "DOING" });
  slash("task-marker", "DONE", true);
  expect(raw()).toMatch(/^DONE +Text\n/);
  expect(raw()).toMatch(/CLOCK: \[[^\]]*\]--\[/);
  undo();
  expect(raw()).toMatch(/^\/done Text\n/);
});

it("a block that cannot take a state says so, and the others in a selection do", () => {
  load(["alias:: p", CODE]);
  expect([changeTitle("b1", { marker: "TODO" }), changeTitle("b1", { priority: "A" }), changeTitle("b1", { marker: null })]).toEqual([false, false, true]);
  expect(changeTitle(["b0", "b1"], { marker: "TODO" })).toBe(false);
  load(["first", CODE, "Text"]);
  expect(changeTitle(["b1", "b2"], { marker: "TODO" })).toBe(true);
  expect(raw("b2")).toBe("TODO Text");
});

describe("a first row of a table, quote or list below a blank line is no title", () => {
  it.each(["| a | b |\n|---|---|\n| c | d |", "> a\n> b", "- a\n- b", "- a", "#+BEGIN_QUOTE\na\n#+END_QUOTE"])("%j", (body) => {
    for (const above of ["", "id:: u"]) {
      const below = above ? `\n${above}\n${body}` : `\n${body}`, text = above ? `${above}\n${body}` : below;
      for (const [run, mark] of [[() => command("editor/cycle-todo"), "TODO "], [() => writeField("b1", "state", "TODO"), "TODO "], [() => writeField("b1", "priority", "A"), "[#A] "],
        [() => changeTitle("b1", { heading: 2 }), "## "]] as const) {
        load(["first", text]);
        run();
        expect(raw()).toBe(mark + below);
      }
    }
  });
});

it.each(["NOTE", "TIP", "WARNING", "CENTER", "QUOTE"])("a repeating date in a %s box is no date of the task", (box) => {
  const example = `#+BEGIN_${box}\nSCHEDULED: <2026-07-01 Wed +1w>\n#+END_${box}`, date = (day: string) => `SCHEDULED: <2026-07-${day} Wed +1w>`;
  for (const as of ["md", "org"] as const) for (const done of [() => toggleBlockCheckbox("b1"), () => writeField("b1", "state", "DONE")]) {
    load(["first", `TODO Text\n${example}`], as);
    done();
    expect(raw()).toBe(`DONE Text\n${example}`);
    load(["first", `TODO Text\n${date("01")}\n${example}`], as);
    done();
    expect(raw()).toBe(`TODO Text\n${date("08")}\n${example}`);
  }
});

it("a mark is taken away once, also when the next word looks like one", () => {
  for (const [text, run, want] of [
    ["DONE TODO list cleanup", () => command("editor/cycle-todo"), "TODO list cleanup"],
    ["DONE WAIT for Bob", () => writeField("b1", "state", ""), "WAIT for Bob"],
    ["TODO TODO items", () => writeField("b1", "state", ""), "TODO items"],
    ["[#A] [#B] x", () => writeField("b1", "priority", ""), "[#B] x"],
  ] as const) {
    load(["first", text]);
    run();
    expect(raw()).toBe(want);
  }
});

describe("a title below a property or behind a date has the state it begins with", () => {
  const flat = (text: string) => {
    resetStore();
    loadSingle({ name: "P", kind: "page", title: "P", pre_block: null, blocks: [{ id: "t", raw: "Table", collapsed: false, children: [
      { id: "g", raw: "DONE", marker: "DONE", collapsed: false, children: [{ id: "b1", raw: text, collapsed: false, children: [] }] }] }] });
    expect(flatten("t")).toBe(true);
    return [raw(), !!doc.byId.g];
  };
  it("flattening a group keeps it, and the group's label beside it", () => {
    for (const text of ["id:: u\nWAIT for Bob", "id:: u\nTODO Buy", `${DAY} TODO Buy`]) expect(flat(text)).toEqual([text, true]);
    expect(flat("id:: u\nBuy")).toEqual(["DONE Buy\nid:: u", false]);
  });
  it("the state key goes on from it at the first press, and a cleared cell clears it", () => {
    load(["first", "id:: u\nTODO Buy milk"]);
    command("editor/cycle-todo");
    expect(raw()).toBe("DOING Buy milk\nid:: u");
    load(["first", "id:: u\nTODO Buy milk"]);
    writeField("b1", "state", "");
    expect(raw()).toBe("Buy milk\nid:: u");
  });
  it("a card dropped on a tag column keeps it as its state", () => {
    load(["first", "id:: u\nDONE shopping"]);
    expect(writeTagDelta("b1", { add: "x" })).toBe(true);
    expect(raw()).toBe("DONE shopping #x\nid:: u");
  });
  it("its repeat moves on and its clock stands when it is done", () => {
    clock(true);
    load(["first", "id:: u\nDOING Text\nSCHEDULED: <2026-07-01 Wed +1w>\n:LOGBOOK:\nCLOCK: [2026-07-01 Wed 09:00:00]\n:END:"]);
    changeTitle("b1", { marker: "DONE" });
    expect(raw()).toMatch(/^TODO Text\nid:: u\nSCHEDULED: <2026-07-08 Wed \+1w>\n:LOGBOOK:\nCLOCK: \[[^\]]*\]--\[/);
  });
});

describe("the clock stands in every state but DOING and NOW", () => {
  const log = "\n:LOGBOOK:\nCLOCK: [2026-07-01 Wed 09:00:00]\n:END:", stands = /CLOCK: \[2026-07-01 Wed 09:00:00\]--\[/;
  beforeEach(() => clock(true));
  it.each([["now", "DOING"], ["todo", "NOW"]] as const)("a repeating task of the other workflow (%s, %s)", (flow, state) => {
    for (const done of [() => slash("task-marker", "DONE"), () => toggleBlockCheckbox("b1"), () => writeField("b1", "state", "DONE"), () => command("editor/cycle-todo")]) {
      setWorkflow(flow);
      load(["first", `${state} Text\nSCHEDULED: <2026-07-01 Wed +1w>${log}`]);
      done();
      expect(raw()).toMatch(flow === "now" ? /^LATER Text/ : /^TODO Text/);
      expect(raw()).toMatch(stands);
    }
  });
  it("a state set or typed", () => {
    for (const state of ["TODO", "LATER", "WAITING", "CANCELED", "DONE"]) for (const from of ["DOING", "NOW"]) for (const set of [
      () => changeTitle("b1", { marker: state }), () => { const editor = editing(); editor.commit("DO Text"); editor.commit(`${state} Text`); }]) {
      load(["first", `${from} Text${log}`]);
      set();
      expect(raw()).toMatch(stands);
    }
    for (const state of ["DOING", "NOW"]) {
      load(["first", `DOING Text${log}`]);
      changeTitle("b1", { marker: state });
      expect(raw()).not.toMatch(stands);
    }
  });
});

it("an id or a property written while a state is half typed does not end the kept one", async () => {
  clock(true);
  for (const meanwhile of [() => ensureBlockId("b1"), () => setBlockProperty("b1", "k", "v")]) {
    load(["first", "DOING Text\n:LOGBOOK:\nCLOCK: [2026-07-01 Wed 09:00:00]\n:END:"]);
    const editor = editing(), typed = (state: string) => editor.commit(editor.visible().replace(/^\S+/, state));
    typed("DO");
    await meanwhile();
    typed("DON");
    typed("DONE");
    expect(raw()).toMatch(/^DONE Text/);
    expect(raw()).toMatch(/CLOCK: \[2026-07-01 Wed 09:00:00\]--\[/);
  }
});
