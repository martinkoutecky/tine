import { readFileSync } from "node:fs";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { clearSelection, selectedIds } from "../actions";
import { node, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { initParser } from "../text/parse";
import { editorCommandTable, type EditorCommandTarget } from "./editorCommands";

// The command table over a fake engine: each command's decision, seen only through
// the adapter calls it makes and the document state it changes.
function fake(text: string, start: number, end = start, over: Partial<EditorCommandTarget> = {}) {
  const calls: unknown[] = [];
  const target: EditorCommandTarget = {
    id: "b", surface: "main", scope: null, cell: null, embedExit: null, collapse: null, capture: false,
    format: () => "md", calc: () => false, code: () => false,
    ready: () => true, current: () => true, element: () => document.createElement("div"),
    text: () => text, selection: () => ({ start, end, direction: start === end ? "none" : "forward" }),
    commit: raw => calls.push(["commit", raw]), retitle: value => { calls.push(["retitle", value]); return "LATER alpha beta"; }, edit: edit => calls.push(["edit", edit]),
    splice: edit => calls.push(["splice", edit]), softNewline: () => calls.push(["softNewline"]),
    closeCompletion: () => calls.push(["closeCompletion"]), atEdge: () => false, restoreMoved: () => () => {},
    ...over,
  };
  return { table: editorCommandTable(target), calls };
}

beforeAll(async () => { await initParser(); });
afterEach(() => { clearSelection(); resetStore(); });
const load = (raw: string, children = false) => loadSingle({ name: "P", kind: "page", title: "P", pre_block: null,
  blocks: [{ id: "b", raw, collapsed: false, children: children ? [{ id: "c", raw: "child", collapsed: false, children: [] }] : [] }] });

describe("editorCommandTable", () => {
  it("declines every command while the engine is not ready, touching nothing", () => {
    const { table, calls } = fake("alpha beta", 0, 10, { ready: () => false, atEdge: () => true });
    for (const [id, run] of Object.entries(table)) expect(run(), id).toBe(false);
    expect(calls).toEqual([]);
  });

  it("formats the selection through the engine's formatting path", () => {
    const { table, calls } = fake("alpha beta", 0, 10);
    for (const id of ["editor/bold", "editor/italics", "editor/strike-through", "editor/highlight", "editor/insert-link"]) expect(table[id]()).toBe(true);
    expect(calls.map(call => (call as [string, { text: string; start: number; end: number }])[1])).toMatchObject([
      { text: "**alpha beta**", start: 2, end: 12 }, { text: "*alpha beta*", start: 1, end: 11 },
      { text: "~~alpha beta~~", start: 2, end: 12 }, { text: "==alpha beta==", start: 2, end: 12 },
      { text: "[alpha beta]()" },
    ]);
  });

  it("cycles the task marker of the editor's text and shows what was stored, keeping the caret at its place", () => {
    const { table, calls } = fake("alpha beta", 7);
    expect(table["editor/cycle-todo"]()).toBe(true);
    expect(calls).toEqual([["retitle", "alpha beta"], ["edit", { text: "LATER alpha beta", start: 13, end: 13 }]]);
  });

  it("leaves the key to the engine where a command declines", () => {
    expect(fake("alpha beta", 0, 5).table["editor/copy-embed"]()).toBe(false);
    expect(fake("alpha beta", 0, 5).table["editor/select-all"]()).toBe(false);
    expect(fake("alpha beta", 10).table["editor/select-block-down"]()).toBe(false);
    expect(fake("alpha beta", 10).table["editor/select-embedding-block"]()).toBe(false);
  });

  it("publishes the text before acting on the block, and selects the row's block", () => {
    load("alpha beta", true);
    const { table, calls } = fake("alpha beta", 0, 10);
    expect(table["editor/select-all"]()).toBe(true);
    expect(calls).toEqual([["commit", "alpha beta"]]);
    expect(selectedIds()).toEqual(["b", "c"]);
  });

  it("selects the host when a whole-block embed's root row stands for it", () => {
    load("alpha beta");
    const host = { id: "b", scope: null, surface: "main" };
    const { table } = fake("text", 0, 0, { id: "embedded", atEdge: () => true, rowHost: () => host });
    expect(table["editor/select-block-up"]()).toBe(true);
    expect(selectedIds()).toEqual(["b"]);
  });

  it("collapses the block itself where no surface owns its fold", () => {
    load("alpha beta", true);
    expect(fake("alpha beta", 10).table["editor/collapse"]()).toBe(true);
    expect(node("b").collapsed).toBe(true);
  });

  it("does nothing for a comment in the capture window but owns the key", () => {
    const { table, calls } = fake("alpha beta", 0, 5, { capture: true });
    expect(table["editor/comment"]()).toBe(true);
    expect(calls).toEqual([]);
  });

  it("puts a soft newline through the engine", () => {
    const { table, calls } = fake("alpha", 5);
    expect(table["editor/soft-newline"]()).toBe(true);
    expect(calls).toEqual([["softNewline"]]);
  });
});

// Neither engine decides what a configured command does: the verbs are called only from the table.
for (const adapter of ["editor/ClassicBlockEditor.tsx", "editor/cm6Structure.ts", "editor/cm6Formatting.tsx", "editor/editorClipboard.ts", "editor/Cm6BlockEditor.tsx"]) {
  it(`${adapter} leaves command decisions to the command table`, () => {
    const source = readFileSync(`src/${adapter}`, "utf8");
    const verbs = ["toggleInlineFormat", "insertLink", "cycleMarkerSmart", "commentFromEditor", "selectBlockSubtree", "moveItem", "moveBlockFeed",
      "setCollapsed", "insertSiblingAfterSubtree", "indentKeyIntent", "noticeMoveOutOfView"];
    for (const verb of verbs) expect(source, verb).not.toMatch(new RegExp(`\\b${verb}\\s*\\(`));
    expect(source).not.toMatch(/copyBlockLink\([^)]*"embed"/);
  });
}
